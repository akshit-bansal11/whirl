// Clicks and pictures in the wheel page of an e2e build, for the PowerShell tests.
//   node e2e/cdp.mjs click "<js that yields an element>" [picture.png]
//   node e2e/cdp.mjs shot picture.png
import fs from "node:fs";

const [command, first, second] = process.argv.slice(2);
const targets = await (await fetch("http://127.0.0.1:9222/json/list")).json();
const page = targets.find((t) => t.type === "page" && !t.url.includes("settings"));
if (!page) throw new Error("no wheel page");

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.addEventListener("open", resolve);
  ws.addEventListener("error", () => reject(new Error("CDP connection failed")));
});
let id = 0;
function send(method, params = {}) {
  id += 1;
  const mine = id;
  return new Promise((resolve, reject) => {
    const hear = (event) => {
      const message = JSON.parse(String(event.data));
      if (message.id !== mine) return;
      ws.removeEventListener("message", hear);
      if (message.error) reject(new Error(`${method}: ${message.error.message}`));
      else resolve(message.result);
    };
    ws.addEventListener("message", hear);
    ws.send(JSON.stringify({ id: mine, method, params }));
  });
}

async function shot(file) {
  const { data } = await send("Page.captureScreenshot");
  fs.writeFileSync(file, Buffer.from(data, "base64"));
}

if (command === "shot") {
  await shot(first);
} else {
  const expression = `(() => { const r = (${first})?.getBoundingClientRect();
    return r ? { x: r.x + r.width / 2, y: r.y + r.height / 2 } : null; })()`;
  const { result } = await send("Runtime.evaluate", { expression, returnByValue: true });
  if (!result.value) throw new Error(`nothing to click: ${first}`);
  const at = { ...result.value, button: "left", clickCount: 1 };
  await send("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
  console.log(`clicked at ${Math.round(at.x)},${Math.round(at.y)}`);
  if (second) await shot(second);
}
ws.close();
