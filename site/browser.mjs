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
const waiting = new Map(), errors = [], failures = [];
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) { const [ok, no] = waiting.get(m.id); waiting.delete(m.id); return m.error ? no(new Error(m.error.message)) : ok(m.result); }
  const p = m.params;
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
// Waits until the model has drawn its last frame.
const settle = async () => {
  let was = null;
  for (let i = 0; i < 30; i++) {
    await sleep(350);
    const now = await js("document.getElementById('stage')?.dataset.frames ?? ''");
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

// Puts the page at a place in scene i: 0 its top, 0.5 half way to the next.
const SCENES = ["top", "wheel", "convert", "formats", "customize", "light", "install", "questions"];
const goTo = (i, part = 0) => js(`(() => {
  const ids = "${SCENES}".split(","), top = (n) => (n ? document.getElementById(ids[n]).getBoundingClientRect().top + scrollY : 0);
  const end = ${i} + 1 < ids.length ? top(${i} + 1) : document.documentElement.scrollHeight - innerHeight;
  scrollTo({ top: top(${i}) + (end - top(${i})) * ${part}, behavior: "instant" });
})()`);

const mouse = (type, x, y, buttons = 0) => send("Input.dispatchMouseEvent", { type, x, y, button: buttons || type !== "mouseMoved" ? "left" : "none", buttons, clickCount: type === "mouseMoved" ? 0 : 1 });
const click = async (x, y) => { await mouse("mouseMoved", x, y); await mouse("mousePressed", x, y, 1); await mouse("mouseReleased", x, y); };
const key = async (name, code = name) => {
  for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: name, code, windowsVirtualKeyCode: { Tab: 9, Enter: 13, Escape: 27, ArrowRight: 39, Shift: 16 }[name] });
};
const box = (selector) => js(`(() => { const r = document.querySelector('${selector}').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, side: r.width, height: r.height }; })()`);
const data = (name) => js(`document.getElementById('stage').dataset.${name} ?? ""`);
const said = () => js("document.getElementById('hero-output').textContent");

try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");

  // Every scene on a desk and on a phone, and the three that differ most everywhere else.
  const SIZES = [[1440, 900], [390, 844], [360, 740], [768, 1000], [1024, 768], [1920, 1080], [2560, 1440], [844, 390]];
  for (const [width, height] of SIZES) {
    await view(width, height);
    await open();
    check(await js("document.documentElement.classList.contains('has-stage')"), `${width}px: the stage runs`);
    const every = width === 1440 || width === 390;
    for (const [i, scene] of SCENES.entries()) {
      if (!every && !["top", "wheel", "formats"].includes(scene)) continue;
      await goTo(i);
      await shot(`${width}-${i}-${scene}-a`);
      await contrast(`${width}px ${scene}`);
      await goTo(i, 0.5);
      await shot(`${width}-${i}-${scene}-b`);
    }
    if (every) {
      await goTo(0);
      await shot(`${width}-full`, true);
    }
  }

  for (const [width, height] of [[320, 700], ...SIZES, [1280, 800]]) {
    await view(width, height);
    await open();
    const over = await js("document.documentElement.scrollWidth - document.documentElement.clientWidth");
    check(over <= 0, `${width}px has no sideways scroll (${over})`);
    const small = await js(`[...document.querySelectorAll('body *')].filter((e) => !e.closest('.skip-link') && [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && e.checkVisibility()).filter((e) => parseFloat(getComputedStyle(e).fontSize) < 12.95).map((e) => e.textContent.trim().slice(0, 20))`);
    check(small.length === 0, `${width}px has no text under 13 px ${small.join(" | ")}`);
    // Controls: 24 px at least, buttons and fields 44. Links inside running text are exempt.
    const tiny = await js(`[...document.querySelectorAll('button, .btn, summary, input:not([type="radio"]), .segmented label, .nav-link, .footer-link')].filter((e) => !e.closest('.skip-link') && e.checkVisibility({ visibilityProperty: true })).filter((e) => { const r = e.getBoundingClientRect(), min = e.matches('.nav-link, .footer-link') ? 24 : 44; return r.width && (r.width < 24 || r.height < min - 0.5); }).map((e) => e.tagName + ' ' + e.textContent.trim().slice(0, 20))`);
    check(tiny.length === 0, `${width}px: targets are large enough ${tiny.join(" | ")}`);
    if (width >= 1280) {
      // What is seen in each scene, from its leftmost to its rightmost thing, against the window.
      const narrow = await js(`[...document.querySelectorAll('[data-scene]')].map((scene) => {
        let left = Infinity, right = -Infinity;
        const add = (r) => { if (r.width > 1) { left = Math.min(left, r.left); right = Math.max(right, r.right); } };
        const walk = document.createTreeWalker(scene, NodeFilter.SHOW_TEXT);
        for (let node = walk.nextNode(); node; node = walk.nextNode()) {
          if (!node.data.trim() || !node.parentElement.checkVisibility()) continue;
          const range = new Range();
          range.selectNodeContents(node);
          for (const r of range.getClientRects()) add(r);
        }
        for (const e of scene.querySelectorAll('img, canvas, input, .btn, .slot, .format-row, .metric, .faq-item, .file-chip')) if (e.checkVisibility()) add(e.getBoundingClientRect());
        return [scene.dataset.scene, Math.round(((right - left) / document.documentElement.clientWidth) * 1000) / 1000];
      }).filter(([, w]) => w < 0.9)`);
      check(narrow.length === 0, `${width}px: content spans 90 % of the window ${JSON.stringify(narrow)}`);
    }
    const lcp = await js(`new Promise((done) => new PerformanceObserver((list) => done(list.getEntries().at(-1).element?.id ?? "")).observe({ type: "largest-contentful-paint", buffered: true }))`);
    check(lcp === "hero-title", `${width}px: the largest paint is the headline (${lcp})`);
  }

  // What must be inside the first screen is.
  await view(844, 390);
  await open();
  const foot = await js("document.querySelector('.hero .btn-primary').getBoundingClientRect().bottom");
  check(foot <= 390, `844x390: the download button is on the first screen (${foot})`);
  await view(1440, 900);
  await open();
  await goTo(5);
  const low = await js("document.querySelector('.measured').getBoundingClientRect().bottom");
  check(low <= 900, `1440x900: the numbers fit under their heading (${low})`);

  // The stage covers the window wherever the page is scrolled: its box, what it has drawn, and
  // what the screen shows. Its darkest colour is not black, so a black row is a row not drawn.
  for (const [width, height] of [[1440, 900], [390, 844]]) {
    await view(width, height);
    await open();
    const bad = [];
    const end = await js("document.documentElement.scrollHeight - innerHeight");
    for (let y = height / 3; y < end; y += height / 3) {
      const seen = await js(`new Promise((done) => {
        const stage = document.getElementById("stage");
        addEventListener("scroll", () => requestAnimationFrame(() => {
          const copy = document.createElement("canvas"), r = stage.getBoundingClientRect();
          copy.width = 1;
          copy.height = stage.height;
          const c = copy.getContext("2d");
          c.drawImage(stage, 2, 0, 1, stage.height, 0, 0, 1, stage.height);
          const pixels = c.getImageData(0, 0, 1, stage.height).data;
          let black = 0;
          for (let i = 0; i < pixels.length; i += 4) black += !(pixels[i] || pixels[i + 1] || pixels[i + 2]);
          done({ black, box: [r.left, r.top, r.width - document.documentElement.clientWidth, r.height - innerHeight].join() });
        }), { once: true });
        scrollTo({ top: ${y}, behavior: "instant" });
      })`);
      await sleep(150);
      const picture = decode(await capture());
      let rows = 0;
      for (let row = 0; row < picture.height; row++) {
        const at = (row * picture.width + 2) * picture.n;
        rows += !(picture.out[at] || picture.out[at + 1] || picture.out[at + 2]);
      }
      if (seen.black || rows || seen.box !== "0,0,0,0") bad.push(`at ${Math.round(y)}: canvas ${seen.black}, screen ${rows}, box ${seen.box}`);
    }
    check(bad.length === 0, `${width}px: the stage covers the window while scrolling ${bad.slice(0, 8).join(" | ")}`);
  }

  // The hand on the model.
  await view(1440, 900);
  await open();
  await shot("state-rest");
  let wheel = await box(".hero [data-anchor]");
  // A place of the inner ring: its number counts clockwise from the top.
  const at = (place, radius = 0.27) => [wheel.x + Math.sin((place * Math.PI) / 4) * wheel.side * radius, wheel.y - Math.cos((place * Math.PI) / 4) * wheel.side * radius * 0.9];
  const hovered = [];
  for (const place of [0, 2, 4, 6]) {
    await mouse("mouseMoved", ...at(place));
    await settle();
    hovered.push(`${await data("over")}/${await data("raised")}`);
    if (place === 2) await shot("state-hover");
  }
  check(hovered.join() === "1:0/1:0,1:2/1:2,1:4/1:4,1:6/1:6", `hover raises the place under the pointer: ${hovered}`);
  await mouse("mouseMoved", ...at(2));
  await mouse("mousePressed", ...at(2), 1);
  await shot("state-pressed");
  await mouse("mouseReleased", ...at(2));
  await shot("state-ring");
  const solid = [await said(), await data("raised")];
  await open();
  await js("document.querySelector('input[name=view][value=flat]').click()");
  await settle();
  await shot("state-flat");
  const flat = await box("#hero-wheel");
  await click(flat.x + flat.side * 0.23, flat.y);
  await settle();
  const flatSaid = await said();
  check(solid[0] === flatSaid, `a press on the model opens what the flat wheel opens: "${solid[0]}" and "${flatSaid}"`);

  await open();
  const still = await capture();
  const from = at(2);
  await mouse("mouseMoved", ...from);
  await mouse("mousePressed", ...from, 1);
  for (let i = 1; i <= 12; i++) await mouse("mouseMoved", from[0] - i * 14, from[1] + i * 5, 1);
  await shot("state-turned");
  check(!(await capture()).equals(still), "a drag turns the model");
  // Frames while the hand keeps moving it.
  await js("window.frames_ = { from: performance.now(), count: Number(document.getElementById('stage').dataset.frames) }");
  for (let i = 0; i < 90; i++) await mouse("mouseMoved", from[0] - 100 + Math.sin(i / 6) * 120, from[1] + Math.cos(i / 6) * 40, 1);
  const time = await js("(performance.now() - window.frames_.from) / (Number(document.getElementById('stage').dataset.frames) - window.frames_.count)");
  console.log(`frame time while dragged, average: ${time.toFixed(1)} ms at ${await js("document.getElementById('stage').width")} px wide (software GL)`);
  await mouse("mouseReleased", ...from);

  await open();
  await key("Shift", "ShiftLeft");
  await js("document.getElementById('hero-wheel').focus()");
  await key("ArrowRight");
  await shot("state-keyboard");
  check((await data("raised")) !== "", "the place with the keyboard focus is raised");

  await open();
  await goTo(2);
  await settle();
  const chip = await box('[data-preset="photo"]');
  const over = await box(".file [data-anchor]");
  await mouse("mouseMoved", chip.x, chip.y);
  await mouse("mousePressed", chip.x, chip.y, 1);
  for (let i = 1; i <= 10; i++) await mouse("mouseMoved", chip.x + ((over.x - chip.x) * i) / 10, chip.y + ((over.y - over.side * 0.27 - chip.y) * i) / 10, 1);
  await shot("state-file-held");
  check((await data("held")) === "photo", "the file card is in the hand over the wheel");
  // The release, watched: the top row of the real screen over 30 frames, before and after.
  const tall = () => js("document.querySelector('.file').offsetHeight");
  const height = await tall(), gaps = [];
  const look = async (when, i) => {
    const picture = decode(await capture());
    let black = 0;
    for (let x = 0; x < picture.width; x++) {
      const p = x * picture.n;
      black += !(picture.out[p] || picture.out[p + 1] || picture.out[p + 2]);
    }
    if (black) gaps.push(`${when} ${i}: ${black} px, scrollY ${await js("scrollY")}`);
  };
  for (let i = 0; i < 5; i++) await look("held", i);
  await mouse("mouseReleased", over.x, over.y - over.side * 0.27);
  for (let i = 0; i < 30; i++) await look("after", i);
  check(gaps.length === 0, `the top row is drawn through a drop: ${gaps.length} frames not, ${gaps.slice(0, 4).join(" | ")}`);
  await sleep(1500);
  await shot("state-file-dropped");
  const answer = () => js("document.querySelector('#result-card:not(.is-empty) #result-name')?.textContent ?? ''");
  check((await answer()) === "photo.png", `the answer of a drop stays: "${await answer()}"`);
  check((await tall()) === height, `the answer does not make the section grow (${height}, ${await tall()})`);
  await goTo(3);
  await settle();
  await goTo(2);
  await settle();
  check((await answer()) === "photo.png", "the answer is there after leaving the scene and coming back");
  await js("document.getElementById('files-reset').click()");
  check((await answer()) === "", "reset takes the answer away");

  for (const places of [4, 10]) {
    await open();
    await goTo(4);
    await settle();
    await js(`(() => { const i = document.getElementById('look-places'); i.value = ${places}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await shot(`state-places-${places}`);
  }

  // A finger that goes up over the wheel scrolls the page; one on the words is the measure.
  await view(390, 844);
  const swipe = async (selector) => {
    await open();
    const { x, y } = await box(selector);
    const from = Math.min(y, 700), touch = (type, dy) => send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y: from - dy }] });
    await touch("touchStart", 0);
    for (let i = 1; i <= 15; i++) await touch("touchMove", i * 20);
    await touch("touchEnd", 0);
    await sleep(800);
    return js("scrollY");
  };
  const words = await swipe(".hero .lead"), swiped = await swipe(".hero [data-anchor]");
  check(swiped > 100, `touch scrolls the page over the wheel (${swiped}, on the words ${words})`);

  await view(1440, 900, true);
  await open();
  await shot("reduced-top");
  await goTo(1, 0.5);
  await shot("reduced-parts");

  // A page at rest draws nothing, and scrolling away and back brings the same picture.
  await view(1440, 900);
  await open();
  await goTo(1, 0.4);
  await settle();
  await js("document.querySelector('.site-header').style.visibility = 'hidden'");
  const before = await capture();
  await sleep(800);
  check((await capture()).equals(before), "nothing moves while the page rests");
  await goTo(5, 0.2);
  await settle();
  await goTo(1, 0.4);
  await settle();
  check((await capture()).equals(before), "scrolling back gives the same picture");

  await open();
  const filter = async (value) => js(`(() => { const i = document.getElementById('format-filter'); i.value = '${value}'; i.dispatchEvent(new Event('input')); return [document.querySelectorAll('li:not(.is-hidden) > .format-row').length, document.getElementById('format-empty').textContent]; })()`);
  const [hit, none] = await filter("dxf");
  check(hit === 1 && none === "", `filter shows the match: ${hit}`);
  const [zero, message] = await filter("qqqq");
  check(zero === 0 && message.includes("qqqq"), `filter says when nothing matches: "${message}"`);
  const [back, gone] = await filter("");
  check(back === 10 && gone === "", `filter cleared shows all: ${back}`);

  await goTo(2);
  await sleep(1500);
  const live = await js("[...document.querySelectorAll('canvas.wheel')].map((c) => c.dataset.live)");
  check(live.join() === "true", `there is one wheel and it is live: ${live}`);
  await js(`document.querySelector('[data-preset="three"]').click()`);
  await shot("state-three-files");

  await open();
  check(errors.length === 0, `no console or CSP error ${errors.join(" | ")}`);
  errors.length = 0;

  // Without WebGL, and without script.
  const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", { source: "const get = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (kind, ...rest) { return kind === 'webgl2' ? null : get.call(this, kind, ...rest); };" });
  await open();
  await shot("nowebgl-top");
  await contrast("no WebGL");
  await shot("nowebgl-full", true);
  await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  await send("Emulation.setScriptExecutionDisabled", { value: true });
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
