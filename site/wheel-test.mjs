// The wheel alone (wheel.js and wheel.wasm) in the runner's Chrome, on a canvas of the test's
// own. Run after build.mjs. No packages. Writes a picture to shots/.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const shots = dir + "shots/";
mkdirSync(shots, { recursive: true });
const types = { wasm: "application/wasm", ttf: "font/ttf", html: "text/html; charset=utf-8", js: "text/javascript", svg: "image/svg+xml", png: "image/png", txt: "text/plain", xml: "text/xml" };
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

try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");

  // The real wheel, on a canvas of the test's own. 520 CSS pixels at 1 is the poster's size.
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  await open();
  await js(`(async () => {
    const { createWheel } = await import("./wheel.js");
    window.wheelTest = async (kind) => {
      document.getElementById("wheel-test")?.remove();
      const canvas = document.createElement("canvas");
      canvas.id = "wheel-test";
      Object.assign(canvas.style, { position: "fixed", left: "0", top: "0", width: "520px", height: "520px", zIndex: "9999" });
      document.body.append(canvas);
      window.testWheel?.destroy();
      window.testWheel = await createWheel(canvas, { kind });
    };
    window.pixels = () => document.getElementById("wheel-test").getContext("2d").getImageData(0, 0, 520, 520).data;
    window.digest = () => window.pixels().reduce((sum, value) => (Math.imul(sum, 31) + value) | 0, 0);
    await window.wheelTest("everyday");
  })()`);
  await sleep(500);
  const drawn = await js("window.pixels().filter((v, i) => i % 4 === 3 && v > 200).length");
  check(drawn > 50000, `the wheel is drawn: ${drawn} solid pixels`);
  const differ = await js(`(async () => {
    const poster = new Image();
    poster.src = "./img/wheel.png";
    await poster.decode();
    const other = Object.assign(document.createElement("canvas"), { width: 520, height: 520 }).getContext("2d");
    other.drawImage(poster, 0, 0);
    const a = window.pixels(), b = other.getImageData(0, 0, 520, 520).data;
    return a.reduce((count, value, i) => count + (Math.abs(value - b[i]) > 2), 0);
  })()`);
  check(differ === 0, `the wasm picture is the native one (${differ} channels differ by more than 2)`);
  // Both pictures, to be looked at when they differ.
  if (differ) writeFileSync(shots + "wheel-live.png", Buffer.from((await js("document.getElementById(\x27wheel-test\x27).toDataURL()")).split(",")[1], "base64"));
  if (differ) writeFileSync(shots + "wheel-poster.png", readFileSync(dir + "out/img/wheel.png"));
  const wheelState = () => js("window.testWheel.state()");
  const resting = await js("window.digest()");
  // The fifth slot, straight down; then the second page mark in the hub.
  await mouse("mouseMoved", 260, 378);
  await sleep(400);
  check((await js("window.digest()")) !== resting, "hovering an item changes the picture");
  await mouse("mouseMoved", 269, 306);
  await sleep(700);
  check((await wheelState()).page === 1, "resting on a dot turns the page");
  await js("window.testWheel.reset(); document.getElementById(\x27wheel-test\x27).focus()");
  await key("ArrowRight", "ArrowRight", 39);
  const chosen = (await wheelState()).selected;
  check(chosen !== null, `the arrow keys select: ${JSON.stringify(chosen)}`);
  await js("window.wheelTest(\x27files\x27)");
  await sleep(300);
  await js(`(() => {
    const data = new DataTransfer();
    data.items.add(new File(["x"], "photo.jpg"));
    document.getElementById("wheel-test").dispatchEvent(new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true }));
  })()`);
  await sleep(400);
  const dropped_ = await wheelState();
  check(dropped_.pages > 0, `a dropped file shows converter items: ${dropped_.pages} pages`);
  await shot("wheel-files");
  check(errors.length === 0, `no console or CSP error ${errors.join(" | ")}`);
} finally {
  ws.close();
  chrome.kill();
  server.close();
}
if (failures.length) process.exit(1);
