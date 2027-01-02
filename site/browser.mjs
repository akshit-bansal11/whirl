// Drives the runner's Chrome over the DevTools protocol. No packages. Writes pictures to shots/.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const shots = dir + "shots/";
mkdirSync(shots, { recursive: true });
const types = { html: "text/html; charset=utf-8", js: "text/javascript", svg: "image/svg+xml", png: "image/png", txt: "text/plain", xml: "text/xml" };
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
const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars", "about:blank"], { stdio: "ignore" });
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
const mouse = (type, x, y) => send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
const key = async (name, code, vk, modifiers = 0) => {
  const text = name === "Enter" ? "\r" : undefined;
  await send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key: name, code, windowsVirtualKeyCode: vk, modifiers, text });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: name, code, windowsVirtualKeyCode: vk, modifiers });
  await sleep(100);
};
const box = (selector) => js(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; })()`);
const isOpen = () => js("document.getElementById('hero-wheel').dataset.open === 'true'");
const said = (which) => js(`document.getElementById('${which}').textContent`);
const into = (selector) => js(`document.querySelector('${selector}').scrollIntoView({ behavior: 'instant', block: 'start' })`);

try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");

  await view(1440, 900);
  await open();
  check(await isOpen(), "wheel is visible on load");
  await key("Escape", "Escape", 27);
  check(!(await isOpen()), "Escape closes");
  const stage = await box("#hero-stage");
  await mouse("mousePressed", stage.x + 40, stage.y + 40);
  await mouse("mouseReleased", stage.x + 40, stage.y + 40);
  await sleep(200);
  check(await isOpen(), "wheel opens by click");
  await key("Escape", "Escape", 27);
  await key("q", "KeyQ", 81, 1);
  check(await isOpen(), "wheel opens by Alt+Q");
  const start = await said("hero-output");
  await key("ArrowRight", "ArrowRight", 39);
  await key("Enter", "Enter", 13);
  const ring = await said("hero-output");
  await shot("1440-ring");
  await key("Enter", "Enter", 13);
  const picked = await said("hero-output");
  check(ring !== start && picked !== ring && picked.includes("Notepad"), `keyboard selects a slot: "${picked}"`);
  await key("Escape", "Escape", 27);
  check(!(await isOpen()), "Escape closes after a pick");

  // Opening, fan-out, highlight and page change use the app's times.
  const times = () => js("document.getAnimations().map((a) => a.effect.getTiming().duration)");
  await js("document.getElementById('hero-toggle').click()");
  check((await times()).includes(160), "opening is animated (160 ms)");
  const press = (k) => `document.getElementById('hero-wheel').dispatchEvent(new KeyboardEvent('keydown', { key: '${k}', bubbles: true }));`;
  const ran = await js(press("ArrowRight") + press("ArrowUp") + "document.getAnimations().map((a) => a.effect.getTiming().duration)");
  check(ran.includes(130) && ran.includes(80), `submenu 130 ms and highlight 80 ms: ${ran}`);
  const paged = await js(press("PageDown") + "document.getAnimations().map((a) => a.effect.getTiming().duration)");
  check(paged.includes(150), `page 150 ms: ${paged}`);
  await key("Escape", "Escape", 27);
  check(!(await isOpen()), "Escape closes during an animation");

  const filter = async (value) => js(`(() => { const i = document.getElementById('format-filter'); i.value = '${value}'; i.dispatchEvent(new Event('input')); return [document.querySelectorAll('.format-row:not(.is-hidden)').length, document.getElementById('format-empty').textContent]; })()`);
  const [hit, none] = await filter("dxf");
  check(hit === 1 && none === "", `filter shows the match: ${hit}`);
  const [zero, message] = await filter("qqqq");
  check(zero === 0 && message.includes("qqqq"), `filter says when nothing matches: "${message}"`);
  const [back, gone] = await filter("");
  check(back === 10 && gone === "", `filter cleared shows all: ${back}`);

  await into("#convert");
  const chip = await box('[data-preset="photo"]');
  await mouse("mousePressed", chip.x + 30, chip.y + chip.h / 2);
  await mouse("mouseMoved", chip.x + 60, chip.y + chip.h / 2);
  await sleep(300);
  const wheel = await box("#convert-wheel");
  const tx = wheel.x + wheel.w / 2, ty = wheel.y + wheel.h / 2 - (118 / 520) * wheel.h;
  await mouse("mouseMoved", tx, ty);
  await mouse("mouseReleased", tx, ty);
  await sleep(300);
  const dropped = await said("convert-result");
  check(dropped.includes("photo.png"), `dropping a file shows a result: "${dropped}"`);
  await shot("1440-convert");
  await js(`document.querySelector('[data-preset="three"]').click()`);
  await shot("1440-convert-three");

  for (const [width, height] of [[320, 700], [360, 740], [768, 1000], [1440, 900]]) {
    await view(width, height);
    await open();
    const over = await js("document.documentElement.scrollWidth - document.documentElement.clientWidth");
    check(over <= 0, `${width}px has no sideways scroll (${over})`);
    // No text under 13 px outside the two live wheels; text in the drawing counts at its drawn size.
    const small = await js(`[...document.querySelectorAll('body *')].filter((e) => !e.closest('.wheel-svg, .skip-link') && [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && e.checkVisibility()).filter((e) => {
      const svg = e.closest('svg');
      let scale = 1;
      if (svg) {
        const a = e.getBoundingClientRect(), f = svg.parentElement.getBoundingClientRect();
        if (a.right < f.left || a.left > f.right || a.bottom < f.top || a.top > f.bottom) return false;
        scale = e.getScreenCTM().a;
      }
      return parseFloat(getComputedStyle(e).fontSize) * scale < 12.95;
    }).map((e) => e.textContent.trim().slice(0, 20))`);
    check(small.length === 0, `${width}px has no text under 13 px ${small.join(" | ")}`);
    await shot(`${width}-first`);
    await shot(`${width}-full`, true);
    await into("#hero-stage");
    await shot(`${width}-wheel`);
    await js("document.getElementById('hero-wheel').focus()");
    await key("ArrowRight", "ArrowRight", 39);
    await key("ArrowUp", "ArrowUp", 38);
    await shot(`${width}-submenu`);
    await key("Escape", "Escape", 27);
    await shot(`${width}-closed`);
    await into("#customize");
    const picture = await js(`(async () => { const i = document.querySelector(".settings-shot"); i.scrollIntoView({ behavior: "instant", block: "center" }); await i.decode(); return i.currentSrc.split("/").pop() + " " + i.naturalWidth; })()`);
    check(picture === (width < 900 ? "settings-narrow.png 616" : "settings.png 1440"), `${width}px shows the settings picture: ${picture}`);
    await shot(`${width}-settings`);
    for (const part of ["formats", "customize", "install"]) { await into("#" + part); await shot(`${width}-${part}`); }
    await js(`document.querySelector('[data-preset="pdf"]').click()`);
    await into("#convert-stage");
    await shot(`${width}-converter`);
  }

  await view(1440, 900, true);
  await open();
  await key("Escape", "Escape", 27);
  await key("q", "KeyQ", 81, 1);
  check((await js("document.getAnimations().length")) === 0, "reduced motion: no animation");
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
