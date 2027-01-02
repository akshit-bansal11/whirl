// Drives the runner's Chrome over the DevTools protocol. No packages. Writes pictures to shots/.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const shots = dir + "shots/";
mkdirSync(shots, { recursive: true });
const types = { wasm: "application/wasm", ttf: "font/ttf", webp: "image/webp", html: "text/html; charset=utf-8", js: "text/javascript", svg: "image/svg+xml", png: "image/png", txt: "text/plain", xml: "text/xml" };
const server = createServer((req, res) => {
  let path = req.url.split("?")[0];
  if (!path.startsWith("/whirl/")) return res.writeHead(404).end();
  path = path.slice(7);
  let file = dir + "out/" + (path === "" || path.endsWith("/") ? path + "index.html" : path);
  const ok = !path.includes("..") && existsSync(file);
  if (!ok) file = dir + "out/404.html";
  res.writeHead(ok ? 200 : 404, { "content-type": types[file.split(".").pop()] ?? "application/octet-stream" });
  res.end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const site = `http://127.0.0.1:${server.address().port}/whirl/`;

const profile = mkdtempSync(tmpdir() + "/whirl-");
const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars", "--enable-unsafe-swiftshader", "about:blank"], { stdio: "ignore" });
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
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: width < 600 });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" }] });
};
const open = async (path = "") => {
  await send("Page.navigate", { url: site + path });
  for (let i = 0; i < 100; i++) { await sleep(100); if (await js("document.readyState === 'complete'")) break; }
  await sleep(300);
};
const shot = async (name, full = false) => {
  await sleep(400);
  const size = full ? (await send("Page.getLayoutMetrics")).cssContentSize : null;
  const { data } = await send("Page.captureScreenshot", size ? { captureBeyondViewport: true, clip: { x: 0, y: 0, width: size.width, height: size.height, scale: 1 } } : {});
  writeFileSync(shots + name + ".png", Buffer.from(data, "base64"));
};

// Puts the page at a place in scene i: 0 its top, 0.5 half way to the next.
const SCENES = ["top", "wheel", "convert", "formats", "customize", "light", "install"];
const goTo = (i, part) => js(`(() => {
  const ids = ${JSON.stringify(SCENES)}, top = (n) => (n ? document.getElementById(ids[n]).getBoundingClientRect().top + scrollY : 0);
  const end = ${i} + 1 < ids.length ? top(${i} + 1) : document.documentElement.scrollHeight - innerHeight;
  scrollTo({ top: top(${i}) + (end - top(${i})) * ${part}, behavior: "instant" });
})()`);
const frames = () => js("Number(document.getElementById('scene').dataset.frames ?? 0)");

try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");

  for (const [width, height] of [[1440, 900], [390, 844]]) {
    for (const reduced of [false, true]) {
      const name = `${width}${reduced ? "-reduced" : ""}`;
      await view(width, height, reduced);
      await open();
      const has3d = await js("document.documentElement.classList.contains('has-3d')");
      check(has3d === !reduced, `${name}: 3D is ${reduced ? "off" : "on"}`);
      for (const [i, scene] of SCENES.entries()) {
        for (const [where, part] of [["a-top", 0], ["b-quarter", 0.25], ["c-half", 0.5], ["d-late", 0.75]]) {
          await goTo(i, part);
          await shot(`${name}-${i}-${scene}-${where}`);
        }
      }
      // A page at rest draws nothing.
      await goTo(1, 0.5);
      await sleep(600);
      const still = await frames();
      await sleep(800);
      check((await frames()) === still, `${name}: nothing is drawn while the page rests`);
      await shot(`${name}-full`, true);
    }
  }

  await view(1440, 900);
  await open();
  // Scrolling away and back brings the same picture of the 3D wheel.
  const pixels = () => send("Page.captureScreenshot").then((r) => r.data);
  await goTo(1, 0.4);
  await sleep(500);
  const before = await pixels();
  await goTo(5, 0.2);
  await goTo(1, 0.4);
  await sleep(500);
  check((await pixels()) === before, "scrolling back gives the same picture");

  for (const [width, height] of [[320, 700], [768, 1000], [1440, 900]]) {
    await view(width, height);
    await open();
    const over = await js("document.documentElement.scrollWidth - document.documentElement.clientWidth");
    check(over <= 0, `${width}px has no sideways scroll (${over})`);
    const small = await js(`[...document.querySelectorAll('body *')].filter((e) => !e.closest('.skip-link, .fly-card') && [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && e.checkVisibility()).filter((e) => parseFloat(getComputedStyle(e).fontSize) < 12.95).map((e) => e.textContent.trim().slice(0, 20))`);
    check(small.length === 0, `${width}px has no text under 13 px ${small.join(" | ")}`);
    const lcp = await js(`new Promise((done) => new PerformanceObserver((list) => done(list.getEntries().at(-1).element?.id ?? "")).observe({ type: "largest-contentful-paint", buffered: true }))`);
    check(lcp === "hero-title", `${width}px: the largest paint is the headline (${lcp})`);
  }

  await view(1440, 900);
  await open();
  const filter = async (value) => js(`(() => { const i = document.getElementById('format-filter'); i.value = '${value}'; i.dispatchEvent(new Event('input')); return [document.querySelectorAll('.format-row:not(.is-hidden)').length, document.getElementById('format-empty').textContent]; })()`);
  const [hit, none] = await filter("dxf");
  check(hit === 1 && none === "", `filter shows the match: ${hit}`);
  const [zero, message] = await filter("qqqq");
  check(zero === 0 && message.includes("qqqq"), `filter says when nothing matches: "${message}"`);
  const [back, gone] = await filter("");
  check(back === 10 && gone === "", `filter cleared shows all: ${back}`);

  await goTo(2, 0);
  await sleep(1500);
  const live = await js("[...document.querySelectorAll('#hero-wheel, #files-wheel')].map((c) => c.dataset.live)");
  check(live.join() === "true,true", `the wheels are live: ${live}`);
  await js(`document.querySelector('[data-preset="three"]').click()`);
  await shot("1440-convert-three");

  await open();
  check(errors.length === 0, `no console or CSP error ${errors.join(" | ")}`);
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
