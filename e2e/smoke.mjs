import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const EXE = path.resolve("target/release/whirl.exe");
const OUT_DIR = path.resolve("e2e/out");
const TAP_PS1 = path.resolve("e2e/tap.ps1");
const SCREEN_PS1 = path.resolve("e2e/screen.ps1");
const LOG_PATH = path.join(process.env.APPDATA ?? "", "Whirl", "logs", "whirl.log");
const CDP_URL = "http://127.0.0.1:9222/json/list";
const REPEATS = 10;
const MEDIAN_LIMIT_MS = 150;
const DEBOUNCE_GAP_MS = 300;
const POLL_MS = 50;

const READY_RE = /\bready\b/;
const PAINTED_RE = /painted session=(\d+) ms=(\d+(?:\.\d+)?)/;
const CLOSE_RE = /close reason=([^\s]+)/;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function readLog() {
  try {
    return fs.readFileSync(LOG_PATH, "utf8");
  } catch {
    return "";
  }
}

async function waitForMatch(startOffset, pattern, timeoutMs, label) {
  let offset = startOffset;
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const content = readLog();
    if (content.length < offset) {
      offset = 0;
    }
    const slice = content.slice(offset);
    const match = slice.match(pattern);
    if (match) {
      return { match, nextOffset: content.length };
    }
    await sleep(POLL_MS);
  }
  throw new Error(`Timed out after ${timeoutMs} ms waiting for ${label}`);
}

function runPs1(script, args = []) {
  const res = spawnSync(
    "powershell",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script, ...args],
    { encoding: "utf8" },
  );
  if (res.status !== 0) {
    throw new Error(`${path.basename(script)} failed (${res.status}): ${res.stderr.trim()}`);
  }
}

async function captureWheelScreenshot(outFile) {
  const deadline = Date.now() + 5000;
  let targets = null;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(CDP_URL);
      if (res.ok) {
        targets = await res.json();
        break;
      }
      lastError = new Error(`CDP HTTP ${res.status}`);
    } catch (err) {
      lastError = err;
    }
    await sleep(100);
  }
  if (!Array.isArray(targets)) {
    throw new Error(`CDP target list unavailable: ${lastError?.message ?? "unknown"}`);
  }
  const page = targets.find(
    (t) => t?.type === "page" && Boolean(t.webSocketDebuggerUrl) && !isSettingsUrl(t.url),
  );
  if (!page) {
    throw new Error("CDP page target for wheel window is missing");
  }

  const data = await new Promise((resolve, reject) => {
    const ws = new WebSocket(page.webSocketDebuggerUrl);
    const timer = setTimeout(() => {
      ws.close();
      reject(new Error("Timed out waiting for Page.captureScreenshot"));
    }, 10000);

    ws.addEventListener("open", () => {
      ws.send(JSON.stringify({ id: 1, method: "Page.captureScreenshot" }));
    });
    ws.addEventListener("message", (event) => {
      const text = typeof event.data === "string" ? event.data : String(event.data);
      const msg = JSON.parse(text);
      if (msg.id !== 1) {
        return;
      }
      clearTimeout(timer);
      ws.close();
      if (msg.error || !msg.result?.data) {
        reject(new Error(`Page.captureScreenshot failed: ${JSON.stringify(msg.error ?? msg)}`));
        return;
      }
      resolve(Buffer.from(msg.result.data, "base64"));
    });
    ws.addEventListener("error", (event) => {
      clearTimeout(timer);
      reject(new Error(`CDP WebSocket error: ${event.message ?? "connection failed"}`));
    });
  });

  fs.writeFileSync(outFile, data);
}

function isSettingsUrl(url) {
  return String(url ?? "").includes("settings");
}

function median(sorted) {
  const mid = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) {
    return sorted[mid];
  }
  return (sorted[mid - 1] + sorted[mid]) / 2;
}

function percentile95(sorted) {
  const index = Math.min(sorted.length - 1, Math.ceil(sorted.length * 0.95) - 1);
  return sorted[index];
}

function stopChild(child) {
  if (!child || child.pid === undefined || child.exitCode !== null) {
    return;
  }
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
  } else {
    child.kill("SIGTERM");
  }
}

async function main() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const initialOffset = readLog().length;
  const child = spawn(EXE, [], { stdio: "ignore" });
  const samples = [];

  try {
    const ready = await waitForMatch(initialOffset, READY_RE, 30000, "ready");
    let offset = ready.nextOffset;

    runPs1(TAP_PS1, ["alt+q"]);
    const first = await waitForMatch(offset, PAINTED_RE, 3000, "painted session=");
    samples.push(Number.parseFloat(first.match[2]));
    offset = first.nextOffset;

    runPs1(SCREEN_PS1, [path.join(OUT_DIR, "desktop.png")]);
    await captureWheelScreenshot(path.join(OUT_DIR, "wheel.png"));

    runPs1(TAP_PS1, ["esc"]);
    const firstClose = await waitForMatch(offset, CLOSE_RE, 3000, "close reason=");
    offset = firstClose.nextOffset;

    for (let i = 1; i <= REPEATS; i += 1) {
      await sleep(DEBOUNCE_GAP_MS);
      runPs1(TAP_PS1, ["alt+q"]);
      const painted = await waitForMatch(
        offset,
        PAINTED_RE,
        3000,
        `painted session= (repeat ${i})`,
      );
      samples.push(Number.parseFloat(painted.match[2]));
      offset = painted.nextOffset;

      runPs1(TAP_PS1, ["esc"]);
      const closed = await waitForMatch(offset, CLOSE_RE, 3000, `close reason= (repeat ${i})`);
      offset = closed.nextOffset;
    }

    if (samples.length === 0) {
      throw new Error("No painted lines recorded");
    }

    const sorted = [...samples].sort((a, b) => a - b);
    const med = median(sorted);
    const p95 = percentile95(sorted);
    const lines = [...samples.map((ms) => `ms=${ms}`), `median=${med}`, `p95=${p95}`, ""];
    fs.writeFileSync(path.join(OUT_DIR, "speed.txt"), lines.join("\n"), "utf8");
    console.log(lines.join("\n").trim());

    if (med > MEDIAN_LIMIT_MS) {
      throw new Error(`Median paint latency ${med} ms exceeds limit of ${MEDIAN_LIMIT_MS} ms`);
    }
  } finally {
    stopChild(child);
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exitCode = 1;
});
