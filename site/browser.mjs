// Drives the runner's Chrome over the DevTools protocol. No packages. Writes pictures to shots/.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { serve } from "./serve.mjs";

const dir = fileURLToPath(new URL(".", import.meta.url));
const shots = dir + "shots/";
mkdirSync(shots, { recursive: true });
const { server, site } = await serve(dir);

const profile = mkdtempSync(tmpdir() + "/whirl-");
const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars", "--window-size=2600,1600", "--enable-unsafe-swiftshader", "about:blank"], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let port;
for (let i = 0; i < 300 && !port; i++) {
  await sleep(100);
  if (existsSync(profile + "/DevToolsActivePort")) port = readFileSync(profile + "/DevToolsActivePort", "utf8").split("\n")[0];
}
if (!port) throw new Error("Chrome did not start within 30 s");
const tab = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const waiting = new Map(), errors = [], failures = [], outside = [];
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) { const [ok, no] = waiting.get(m.id); waiting.delete(m.id); return m.error ? no(new Error(m.error.message)) : ok(m.result); }
  const p = m.params;
  if (m.method === "Network.requestWillBeSent" && !p.request.url.startsWith(site) && !p.request.url.startsWith("data:")) outside.push(p.request.url);
  if (m.method === "Runtime.exceptionThrown") errors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text);
  if (m.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(p.type)) errors.push(p.args.map((a) => a.value ?? a.description).join(" "));
  if (m.method === "Log.entryAdded" && p.entry.level === "error") errors.push(p.entry.text);
};
const send = (method, params = {}) => new Promise((ok, no) => { waiting.set(++id, [ok, no]); ws.send(JSON.stringify({ id, method, params })); });
const js = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
};
const check = (ok, what) => { console.log(`${ok ? "ok  " : "FAIL"} ${what}`); if (!ok) failures.push(what); };

const view = async (width, height, reduced = false) => {
  const phone = width < 600 || height < 500;
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: phone });
  await send("Emulation.setTouchEmulationEnabled", { enabled: phone });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" }] });
};
// Waits until no wheel has drawn for a while.
const settle = async () => {
  let was = null;
  for (let i = 0; i < 20; i++) {
    await sleep(250);
    const now = await js("[...document.querySelectorAll('canvas[data-draws]')].map((c) => c.dataset.draws).join()").catch(() => "");
    if (now === was) return;
    was = now;
  }
};
const open = async (path = "") => {
  await send("Page.navigate", { url: site + path });
  for (let i = 0; i < 100; i++) { await sleep(100); if (await js("document.readyState === 'complete'")) break; }
  await sleep(500);
  await settle();
};
const frames = () => js("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))");
const capture = async (params = {}) => {
  // Two frames; a page with script switched off never answers, so the wait has an end.
  await Promise.race([frames(), sleep(1000)]);
  return Buffer.from((await send("Page.captureScreenshot", params)).data, "base64");
};
const shot = async (name, full = false) => {
  await settle();
  const size = full ? (await send("Page.getLayoutMetrics")).cssContentSize : null;
  const params = size ? { captureBeyondViewport: true, clip: { x: 0, y: 0, width: size.width, height: size.height, scale: 1 } } : {};
  // The first capture after a change can miss parts of the canvas in headless Chrome.
  await capture(params);
  await sleep(200);
  writeFileSync(shots + name + ".png", await capture(params));
};

// The pixels of a screenshot: 8 bit, RGB or RGBA, not interlaced, which is what Chrome writes.
function decode(png) {
  const width = png.readUInt32BE(16), height = png.readUInt32BE(20), n = png[25] === 6 ? 4 : 3, data = [];
  for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at)) {
    if (png.toString("latin1", at + 4, at + 8) === "IDAT") data.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
  }
  const raw = inflateSync(Buffer.concat(data)), row = width * n, out = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const i = y * row + x, a = x >= n ? out[i - n] : 0, b = y ? out[i - row] : 0, c = y && x >= n ? out[i - row - n] : 0;
      const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c);
      const paeth = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      out[i] = raw[y * (row + 1) + 1 + x] + [0, a, b, (a + b) >> 1, paeth][filter];
    }
  }
  return { width, height, n, out };
}
const channel = (c) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4);
const lum = (r, g, b) => 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
const ratio = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

// Every text in the window against the worst pixel behind it: the text is made clear, and what
// is then in its line boxes is its ground.
async function contrast(name) {
  await settle();
  const texts = await js(`(() => {
    const out = [], walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      const el = node.parentElement;
      if (!node.data.trim() || el.closest('.skip-link, .visually-hidden, .status-line:not(.is-said), script, style, noscript') || !el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
      const css = getComputedStyle(el), range = new Range();
      range.selectNodeContents(node);
      const boxes = [...range.getClientRects()].filter((r) => {
        const x = r.left + r.width / 2, y = r.top + r.height / 2, top = document.elementFromPoint(x, y);
        return r.width > 1 && top && (el.contains(top) || top.contains(el));
      // Text cut off by its box is not there to be read.
      }).map((r) => { const cut = css.overflow === "hidden" ? el.getBoundingClientRect() : r; return [Math.max(r.left, cut.left), r.top, Math.min(r.right, cut.right), r.bottom]; });
      if (!boxes.length) continue;
      const size = parseFloat(css.fontSize);
      out.push({ text: node.data.trim().slice(0, 30), colour: css.color.match(/[\\d.]+/g).map(Number), large: size >= 24 || (size >= 18.66 && Number(css.fontWeight) >= 700), boxes });
    }
    const sheet = new CSSStyleSheet();
    sheet.replaceSync('*, *::before, *::after, ::placeholder { color: transparent !important; -webkit-text-fill-color: transparent !important; text-shadow: none !important; transition: none !important; }');
    window.clear = sheet;
    document.adoptedStyleSheets = [sheet];
    return out;
  })()`);
  await capture();
  await sleep(200);
  const picture = decode(await capture());
  await js("document.adoptedStyleSheets = []");
  const poor = [];
  for (const { text, colour, large, boxes } of texts) {
    const ink = lum(...colour);
    let worst = 21;
    for (const [x0, y0, x1, y1] of boxes) {
      for (let y = Math.max(2, Math.ceil(y0)); y < Math.min(picture.height, Math.floor(y1)); y++) {
        for (let x = Math.max(0, Math.ceil(x0)); x < Math.min(picture.width, Math.floor(x1)); x++) {
          const i = (y * picture.width + x) * picture.n;
          worst = Math.min(worst, ratio(ink, lum(picture.out[i], picture.out[i + 1], picture.out[i + 2])));
        }
      }
    }
    if (worst < (large ? 3 : 4.5)) poor.push(`"${text}" ${worst.toFixed(2)}`);
  }
  check(poor.length === 0, `${name}: contrast of ${texts.length} texts ${poor.join(" | ")}`);
}

// The page at a step of the track, 0 to 4, or between two.
const goStep = async (step) => {
  await js(`(() => { const t = document.querySelector(".track"); scrollTo({ top: t.offsetTop + (t.offsetHeight - document.querySelector(".stick").clientHeight) * ${step / 4}, behavior: "instant" }); })()`);
  // The steps move in the next frame, and the page takes files once it rests.
  await sleep(450);
};
const goTo = (id) => js(`scrollTo({ top: document.getElementById("${id}").getBoundingClientRect().top + scrollY - 64, behavior: "instant" })`);
const SECTIONS = ["formats", "customize", "light", "private", "install", "questions"];
const mouse = (type, x, y, buttons = 0) => send("Input.dispatchMouseEvent", { type, x, y, button: buttons || type !== "mouseMoved" ? "left" : "none", buttons, clickCount: type === "mouseMoved" ? 0 : 1 });
const click = async (x, y) => { await mouse("mouseMoved", x, y); await sleep(100); await mouse("mousePressed", x, y, 1); await mouse("mouseReleased", x, y); };
const box = (selector) => js(`(() => { const r = document.querySelector('${selector}').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, side: r.width }; })()`);
const textOf = (id) => js(`document.getElementById("${id}").textContent`);
// Where a place of the wheel, in its 520 units, is seen: a mark laid in the sheet's own flat
// coordinates, read back once the browser has put it in space.
const seen = (x, y, sheet = "#sheet") => js(`(() => {
  const mark = document.createElement("i");
  Object.assign(mark.style, { position: "absolute", left: "${x / 5.2}%", top: "${y / 5.2}%", width: "2px", height: "2px", margin: "-1px" });
  document.querySelector("${sheet}").append(mark);
  const r = mark.getBoundingClientRect();
  mark.remove();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()`);
// A place of the inner ring: its number counts clockwise from the top.
const place = (n, of = 8, r = 130) => [260 + Math.sin((n * 2 * Math.PI) / of) * r, 260 - Math.cos((n * 2 * Math.PI) / of) * r];

try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");
  await send("Network.enable");
  // How long each handler of the page takes.
  await send("Page.addScriptToEvaluateOnNewDocument", { source: `
    window.longest = { ms: 0, type: "" };
    const add = EventTarget.prototype.addEventListener;
    EventTarget.prototype.addEventListener = function (type, fn, options) {
      if (typeof fn !== "function") return add.call(this, type, fn, options);
      return add.call(this, type, function (...args) {
        const from = performance.now();
        try { return fn.apply(this, args); } finally {
          const ms = performance.now() - from;
          if (ms > window.longest.ms) window.longest = { ms, type };
        }
      }, options);
    };` });

  const SIZES = [[1440, 900], [390, 844], [360, 740], [430, 932], [768, 1000], [1024, 768], [1280, 800], [1920, 1080], [2560, 1440], [844, 390]];
  for (const [width, height] of SIZES) {
    await view(width, height);
    await open();
    check(await js("document.documentElement.classList.contains('live')"), `${width}px: the track runs`);
    // The whole disc is on the window and painted, in the two steps where it faces.
    for (const step of [1, 3]) {
      await goStep(step);
      await settle();
      const points = await js(`(() => {
        const r = document.getElementById("wheel").getBoundingClientRect();
        const x = r.left + r.width / 2, y = r.top + r.height / 2, disc = r.width * 172.19 / 520;
        return [[-1, 0], [1, 0], [0, -1], [0, 1]].map(([i, j]) => [x + i * disc, y + j * disc, x + i * (disc - 10), y + j * (disc - 10)]);
      })()`);
      await capture();
      await sleep(200);
      const picture = decode(await capture());
      const whole = points.every(([x, y, inX, inY]) => x >= 0 && x <= width && y >= 0 && y <= height
        // Just inside the rim the disc's grey is seen, not the ground or the floor.
        && picture.out[(Math.round(inY) * picture.width + Math.round(inX)) * picture.n] >= 20);
      check(whole, `${width}px step ${step + 1}: the whole disc is seen`);
    }
    // The three sheets stay inside the window with a gutter.
    await goStep(2);
    await settle();
    const round = [];
    for (let i = 0; i < 12; i++) round.push((await seen(...place(i, 12, 257), ".layer-outer"))[0]);
    check(Math.min(...round) >= 8 && Math.max(...round) <= width - 8, `${width}px step 3: the sheets are inside the window (${Math.round(Math.min(...round))} to ${Math.round(Math.max(...round))})`);
    const every = width === 1440 || width === 390;
    if (every) {
      // Twelve even steps through the track, then every section.
      for (let i = 0; i < 12; i++) {
        await goStep((i * 4) / 11);
        await shot(`${width}-track-${String(i).padStart(2, "0")}`);
      }
      for (let s = 0; s < 5; s++) {
        await goStep(s);
        await contrast(`${width}px step ${s + 1}`);
      }
      for (const id of SECTIONS) {
        await goTo(id);
        await shot(`${width}-${id}`);
        await contrast(`${width}px ${id}`);
      }
      await js("scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' })");
      await shot(`${width}-end`);
    } else {
      for (let s = 0; s < 5; s++) {
        await goStep(s);
        await shot(`${width}-step-${s + 1}`);
      }
      await contrast(`${width}px last step`);
      await goTo("formats");
      await shot(`${width}-formats`);
    }
    const over = await js("document.documentElement.scrollWidth - document.documentElement.clientWidth");
    // What sticks out, by name, when something does.
    const wider = over > 0 ? await js(`[...document.querySelectorAll("body *")].filter((e) => e.getBoundingClientRect().right > document.documentElement.clientWidth + 0.2 && !e.closest(".stick, .tabs")).slice(0, 6).map((e) => e.tagName + "." + e.getAttribute("class") + " " + e.getBoundingClientRect().right.toFixed(1)).join(", ")`) : "";
    check(over <= 0, `${width}px has no sideways scroll (${over}) ${wider}`);
  }

  // A press where an item is seen picks it: lying in the floor, facing, and holding a file.
  await view(1440, 900);
  for (const [step, n, of, id, want] of [[0, 4, 8, "hero-output", "Snipping Tool"], [1, 4, 8, "hero-output", "Snipping Tool"], [3, 0, 9, "files-output", "PNG"]]) {
    await open();
    await goStep(step);
    await settle();
    const [x, y] = await seen(...place(n, of));
    await click(x, y);
    await sleep(500);
    const said = await textOf(id);
    check(said.includes(want), `step ${step + 1}: a press where ${want} is seen picks it: "${said}"`);
  }

  // Facing, the wheel is the app's own picture, pixel for pixel. At this window it is 520 wide.
  await view(1200, 554);
  await open();
  await goStep(1);
  await mouse("mouseMoved", 5, 5);
  await settle();
  const bare = await js(`(() => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync("#field, .veil, .sheet::before, .cap, .scroll-hint { display: none !important; }");
    document.adoptedStyleSheets = [sheet];
    const r = document.getElementById("wheel").getBoundingClientRect();
    return [r.left, r.top, r.width, r.height];
  })()`);
  check(bare.every(Number.isInteger) && bare[2] === 520 && bare[3] === 520, `facing, the wheel lies on whole pixels: ${bare}`);
  await capture();
  await sleep(200);
  // Compared inside the page, through canvases: the policy allows no data: address.
  const differ = await js(`(async () => {
    const img = new Image();
    img.src = "./img/wheel.png";
    await img.decode();
    const pixels = (source) => {
      const c = Object.assign(document.createElement("canvas"), { width: 520, height: 520 }).getContext("2d");
      c.fillStyle = "#060607";
      c.fillRect(0, 0, 520, 520);
      c.drawImage(source, 0, 0);
      return c.getImageData(0, 0, 520, 520).data;
    };
    const wheel = document.getElementById("wheel");
    if (wheel.width !== 520) return "the canvas is " + wheel.width + " wide";
    const a = pixels(wheel), b = pixels(img);
    return a.reduce((n, v, i) => n + (Math.abs(v - b[i]) > 3), 0);
  })()`).catch((error) => error.message);
  check(differ === 0, `facing, the wheel is the app's picture (${differ} channels differ)`);

  // At most one drawing in a frame, and none while the page scrolls.
  await view(1440, 900);
  await open();
  const draws = "[...document.querySelectorAll('canvas[data-draws]')].map((c) => Number(c.dataset.draws))";
  const scrolled = await js(`new Promise((done) => {
    const before = ${draws};
    const end = document.querySelector(".track").offsetHeight - innerHeight;
    let i = 0;
    const step = () => {
      scrollTo({ top: (end * ++i) / 120, behavior: "instant" });
      if (i < 120) requestAnimationFrame(step);
      else requestAnimationFrame(() => done(${draws}.map((n, k) => n - before[k])));
    };
    requestAnimationFrame(step);
  })`);
  check(scrolled.every((n) => n === 0), `nothing is drawn during a scroll: ${scrolled}`);
  await open();
  await goStep(1);
  await js(`(() => {
    window.most = 0;
    let last = Number(document.getElementById("wheel").dataset.draws);
    const watch = () => {
      const now = Number(document.getElementById("wheel").dataset.draws);
      window.most = Math.max(window.most, now - last);
      last = now;
      requestAnimationFrame(watch);
    };
    requestAnimationFrame(watch);
  })()`);
  let slowest = 0;
  for (let i = 0; i < 48; i++) {
    await mouse("mouseMoved", ...(await seen(...place(i % 8))));
    slowest = Math.max(slowest, Number(await js("document.getElementById('wheel').dataset.ms")));
  }
  check((await js("window.most")) <= 1, `at most one drawing in a frame: ${await js("window.most")}`);
  const handler = await js("window.longest");
  console.log(`one drawing: ${slowest} ms at most; longest handler: ${handler.ms.toFixed(1)} ms (${handler.type})`);

  // The states of the wheel.
  await open();
  await goStep(1);
  await mouse("mouseMoved", ...(await seen(...place(2))));
  await shot("state-hover");
  await sleep(500);
  await shot("state-ring");
  await goStep(3);
  await settle();
  const chip = await box('[data-preset="photo"]');
  const to = await seen(...place(0, 9));
  await mouse("mouseMoved", chip.x, chip.y);
  await mouse("mousePressed", chip.x, chip.y, 1);
  for (let i = 1; i <= 10; i++) await mouse("mouseMoved", chip.x + ((to[0] - chip.x) * i) / 10, chip.y + ((to[1] - chip.y) * i) / 10, 1);
  await settle();
  await shot("state-file-held");
  await mouse("mouseReleased", ...to);
  await sleep(600);
  await shot("state-file-dropped");
  check((await textOf("files-output")).includes("PNG"), `a dragged file is dropped on a format: "${await textOf("files-output")}"`);

  await open();
  await goTo("formats");
  const filter = (value) => js(`(() => { const i = document.getElementById('format-filter'); i.value = '${value}'; i.dispatchEvent(new Event('input')); return [document.querySelectorAll('.group:not([hidden]) li.is-match').length, document.getElementById('format-empty').textContent]; })()`);
  const [hit] = await filter("dxf");
  check(hit > 0, `the filter finds and shows a format: ${hit}`);
  await shot("state-filter");
  const [none, message] = await filter("qqqq");
  check(none === 0 && message.includes("qqqq"), `the filter says when nothing matches: "${message}"`);

  await view(1440, 900, true);
  await open();
  check(await js("!document.documentElement.classList.contains('live')"), "reduced motion: no track");
  await shot("reduced-top");
  await shot("reduced-full", true);

  await open();
  check(errors.length === 0, `no console or CSP error ${errors.join(" | ")}`);
  check(outside.length === 0, `no request goes outside ${outside.join(" | ")}`);
  errors.length = 0;

  await send("Emulation.setScriptExecutionDisabled", { value: true });
  await view(1440, 900);
  await open();
  await shot("noscript-top");
  await shot("noscript-full", true);
  await send("Emulation.setScriptExecutionDisabled", { value: false });

  errors.length = 0;
  await open("no/such/page");
  await shot("404");

  await view(1200, 630);
  await open("social.svg");
  await shot("social");

  // Not view(): a width under 600 would be laid out as a phone and scaled.
  await send("Emulation.setDeviceMetricsOverride", { width: 180, height: 180, deviceScaleFactor: 1, mobile: false });
  await open("touch.svg");
  await shot("apple-touch-icon");
} finally {
  ws.close();
  chrome.kill();
  server.close();
}
if (failures.length) process.exit(1);
