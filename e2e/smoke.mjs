import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const EXE = path.resolve("target/release/whirl.exe");
const OUT_DIR = path.resolve("e2e/out");
const TAP_PS1 = path.resolve("e2e/tap.ps1");
const SCREEN_PS1 = path.resolve("e2e/screen.ps1");
const SELECTION_PS1 = path.resolve("e2e/selection.ps1");
const CLOSE_PS1 = path.resolve("e2e/close-settings.ps1");
const LOG_PATH = path.join(process.env.APPDATA ?? "", "Whirl", "logs", "whirl.log");
const CDP_URL = "http://127.0.0.1:9222/json/list";
const CONFIG_PATH = path.join(process.env.APPDATA ?? "", "Whirl", "config.json");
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

async function findPage(settings) {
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
    (t) =>
      t?.type === "page" && Boolean(t.webSocketDebuggerUrl) && isSettingsUrl(t.url) === settings,
  );
  if (!page) {
    throw new Error(`CDP page target for ${settings ? "settings" : "wheel"} window is missing`);
  }
  return page;
}

async function cdp(method, params = {}, settings = false) {
  const page = await findPage(settings);
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(page.webSocketDebuggerUrl);
    const timer = setTimeout(() => {
      ws.close();
      reject(new Error(`Timed out waiting for ${method}`));
    }, 10000);

    ws.addEventListener("open", () => {
      ws.send(JSON.stringify({ id: 1, method, params }));
    });
    ws.addEventListener("message", (event) => {
      const text = typeof event.data === "string" ? event.data : String(event.data);
      const msg = JSON.parse(text);
      if (msg.id !== 1) {
        return;
      }
      clearTimeout(timer);
      ws.close();
      if (msg.error || !msg.result) {
        reject(new Error(`${method} failed: ${JSON.stringify(msg.error ?? msg)}`));
        return;
      }
      resolve(msg.result);
    });
    ws.addEventListener("error", (event) => {
      clearTimeout(timer);
      reject(new Error(`CDP WebSocket error: ${event.message ?? "connection failed"}`));
    });
  });
}

async function captureWheelScreenshot(outFile) {
  const { data } = await cdp("Page.captureScreenshot");
  fs.writeFileSync(outFile, Buffer.from(data, "base64"));
}

async function keyEvent(type, key) {
  await cdp("Input.dispatchKeyEvent", { type, key });
}

async function tap(...keys) {
  for (const key of keys) {
    runPs1(TAP_PS1, [key]);
    await sleep(100);
  }
}

async function shot(name) {
  await sleep(400);
  await captureWheelScreenshot(path.join(OUT_DIR, name));
}

async function openWheel(offset, label) {
  await sleep(DEBOUNCE_GAP_MS);
  runPs1(TAP_PS1, ["alt+q"]);
  return (await waitForMatch(offset, PAINTED_RE, 3000, `painted session= (${label})`)).nextOffset;
}

// Pictures of the real default menu. Nothing is picked here.
async function captureMenu(offset) {
  const opened = await openWheel(offset, "menu");
  await shot("wheel-full.png");
  await tap("right", "up");
  await shot("ring.png");
  runPs1(SCREEN_PS1, [path.join(OUT_DIR, "desktop-ring.png")]);

  // Close the ring, open Clips (7) and step to Clear all. A hold that ran by accident here would
  // only empty the runner's clipboard history.
  await tap("esc", "7", "right");
  // Enter goes through CDP so that its release is timed here: the hold must never complete.
  await keyEvent("rawKeyDown", "Enter");
  const released = sleep(800).then(() => keyEvent("keyUp", "Enter"));
  await sleep(500);
  await captureWheelScreenshot(path.join(OUT_DIR, "hold.png"));
  await released;

  // System (8) has the most slots and the longest labels.
  await tap("esc", "8");
  await shot("system-ring.png");

  await tap("esc", "esc");
  const closed = await waitForMatch(opened, CLOSE_RE, 3000, "close reason= (menu)");
  if (readLog().slice(offset).includes("run kind=")) {
    throw new Error("Something ran while the pictures were taken");
  }
  return closed.nextOffset;
}

function powershell(command) {
  const res = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" });
  return res.stdout.trim();
}

function notepadIds() {
  const out = powershell("(Get-Process -Name notepad -ErrorAction SilentlyContinue).Id");
  return out.split(/\s+/).filter(Boolean).map(Number);
}

// Printed for the record only: a runner does not promise which window is in front.
function foregroundName() {
  return powershell(
    `Add-Type -Namespace W -Name F -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint id);'; $id = 0; [void][W.F]::GetWindowThreadProcessId([W.F]::GetForegroundWindow(), [ref]$id); (Get-Process -Id $id).ProcessName`,
  );
}

// The Windows ring (6) lists what is open. Nothing in it is picked.
async function captureWindows(offset) {
  const opened = await openWheel(offset, "windows");
  await tap("6");
  await shot("windows.png");
  await tap("esc", "esc");
  await waitForMatch(opened, CLOSE_RE, 3000, "close reason= (windows)");
}

// Stopped in main's `finally`: left running, it would keep a failed test from ending.
let textBox = null;

// A window of its own with a text box: the runner's Notepad shows UI Automation no selection.
// A click brings it to the front, then everything in the box is selected.
async function openTextBox() {
  textBox = spawn(
    "powershell",
    ["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File", SELECTION_PS1],
    { stdio: "ignore" },
  );
  const deadline = Date.now() + 20000;
  let front = "";
  while (front !== "powershell" && Date.now() < deadline) {
    await sleep(500);
    powershell(
      `Add-Type -Namespace W -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, System.UIntPtr e);'; [void][W.M]::SetCursorPos(200, 120); [W.M]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [W.M]::mouse_event(4,0,0,0,[UIntPtr]::Zero)`,
    );
    front = foregroundName();
  }
  console.log(`text box foreground=${front}`);
  // Away from the screen edge, so the wheel opens centred on the pointer and no item is under it:
  // a hovered item would open its ring, and the first Escape would only close that.
  powershell(
    `Add-Type -Namespace W -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);'; [void][W.M]::SetCursorPos(512, 384)`,
  );
  await tap("ctrl+a");
}

const WARM_UPS = 5;

// Times the wheel over selected made-up text.
async function measureSelection() {
  const offset = readLog().length;
  await openTextBox();
  // The first reads of a new window are printed and not counted: the app under it may still be
  // building what UI Automation asks it for, and a slow machine needs more than one open for that.
  let ready = false;
  for (let i = 1; i <= WARM_UPS && !ready; i += 1) {
    const warm = readLog().length;
    await openWheel(warm, `selection warm-up ${i}`);
    const slice = readLog().slice(warm);
    console.log(slice.trim());
    ready = /context kind=text /.test(slice);
    await tap("esc");
    await waitForMatch(warm, CLOSE_RE, 3000, `close reason= (selection warm-up ${i})`);
  }
  const samples = [];
  let text = 0;
  for (let i = 0; i <= REPEATS; i += 1) {
    const from = readLog().length;
    await openWheel(from, `selection ${i}`);
    const slice = readLog().slice(from);
    if (/context kind=text /.test(slice)) {
      text += 1;
    }
    if (i === 0) {
      console.log(slice.trim());
      const { result } = await cdp("Runtime.evaluate", {
        expression: "document.body.textContent",
        returnByValue: true,
      });
      await shot("text.png");
      if (!String(result.value).includes("Search")) {
        throw new Error("The text wheel did not open over a selection");
      }
    } else {
      samples.push(Number.parseFloat(slice.match(PAINTED_RE)[2]));
    }
    await tap("esc");
    await waitForMatch(from, CLOSE_RE, 3000, `close reason= (selection ${i})`);
  }
  report("speed-selection.txt", samples);
  console.log(`selection read in ${text} of ${REPEATS + 1} opens`);
  if (readLog().slice(offset).includes("qqqq")) {
    throw new Error("The selected text reached the log");
  }
}

// Apps (1) opens its ring on Notepad, and Enter picks it.
async function openNotepad(offset) {
  const before = new Set(notepadIds());
  await openWheel(offset, "notepad");
  await tap("1", "enter");
  await waitForMatch(offset, /run kind=open/, 3000, "run kind=open");
  let started = [];
  const deadline = Date.now() + 10000;
  while (started.length === 0 && Date.now() < deadline) {
    await sleep(250);
    started = notepadIds().filter((id) => !before.has(id));
  }
  if (started.length === 0) {
    throw new Error("Notepad did not start");
  }
  await sleep(1000);
  console.log(readLog().slice(offset).trim());
  console.log(`notepad started pid=${started.join(",")} foreground=${foregroundName()}`);
  // Taken while Notepad is open, so the ring has a window to show.
  await captureWindows(readLog().length);
  for (const id of started) {
    process.kill(id);
  }
}

function isSettingsUrl(url) {
  return String(url ?? "").includes("settings");
}

// Runs `expression` in one of the two pages and returns its value.
async function evaluate(expression, settings) {
  const { result, exceptionDetails } = await cdp(
    "Runtime.evaluate",
    { expression, awaitPromise: true, returnByValue: true },
    settings,
  );
  if (exceptionDetails) {
    throw new Error(`evaluate failed: ${exceptionDetails.exception?.description ?? "unknown"}`);
  }
  return result.value;
}

async function until(check, label) {
  const deadline = Date.now() + 15000;
  let last = null;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) return value;
    } catch (err) {
      last = err;
    }
    await sleep(200);
  }
  throw new Error(`Timed out waiting for ${label}${last ? `: ${last.message}` : ""}`);
}

// "resolved", or what the command rejected with.
function invokeText(command, args) {
  return `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})
    .then(() => "resolved", (e) => "rejected: " + JSON.stringify(e instanceof Error ? e.message : e))`;
}

function expectUnchanged(before, label) {
  if (!fs.readFileSync(CONFIG_PATH).equals(before)) {
    throw new Error(`config.json changed after ${label}`);
  }
}

// An edit, and the window closed before the autosave is due: the file must still get it.
async function checkCloseSaves() {
  const flag = path.join(OUT_DIR, "close-now");
  fs.rmSync(flag, { force: true });
  const closer = spawn(
    "powershell",
    [
      ...["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", CLOSE_PS1],
      ...["-Flag", flag, "-Config", CONFIG_PATH, "-Text", "Closed-at-once"],
    ],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  let said = "";
  closer.stdout.on("data", (chunk) => {
    said += chunk;
  });
  const exited = new Promise((resolve) => closer.on("exit", resolve));
  await until(() => said.includes("ready"), "the window closer");
  await evaluate(
    `(() => {
      const input = document.querySelector(".slot-fieldset input[type=text]");
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
      set.call(input, "Closed-at-once");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    })()`,
    true,
  );
  fs.writeFileSync(flag, "");
  await exited;
  if (!said.includes("posted=True saved-before-close=False")) {
    throw new Error(`The close did not come before the autosave: ${said}`);
  }
  await until(
    () => fs.readFileSync(CONFIG_PATH, "utf8").includes('"Closed-at-once"'),
    "the edit made just before the close",
  );
  await until(async () => {
    const targets = await (await fetch("http://127.0.0.1:9222/json/list")).json();
    return !targets.some((target) => isSettingsUrl(target.url));
  }, "the settings window to close");
  console.log(`closed at once, edit saved: ${said.trim().split(/\r?\n/).at(-1)}`);
}

// A second run of the app, started with the settings window open.
async function checkSettings() {
  const original = fs.readFileSync(CONFIG_PATH);
  const start = readLog().length;
  const child = spawn(EXE, ["--settings"], { stdio: "ignore" });
  try {
    await waitForMatch(start, READY_RE, 30000, "ready (settings)");
    const slots = `[...document.querySelectorAll('ol[aria-label="Slots"] li .slot-btn')]`;
    const names = await until(
      () => evaluate(`${slots}.length === 8 && ${slots}.map((b) => b.textContent)`, true),
      "eight slot buttons",
    );
    console.log(`settings window open, slot buttons=${names.length}: ${names.join(" | ")}`);
    await sleep(500);
    const { data } = await cdp("Page.captureScreenshot", {}, true);
    fs.writeFileSync(path.join(OUT_DIR, "settings.png"), Buffer.from(data, "base64"));

    // Typed into the page, so the change goes through its own autosave.
    await evaluate(
      `(() => {
        const input = document.querySelector(".slot-fieldset input[type=text]");
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
        set.call(input, "Renamed");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      })()`,
      true,
    );
    await until(
      () => fs.readFileSync(CONFIG_PATH, "utf8").includes('"Renamed"'),
      "the renamed slot in config.json",
    );
    // The settings window is still open here, so this also proves Alt+Q works beside it.
    await openWheel(readLog().length, "renamed");
    await until(
      () => evaluate(`Boolean(document.querySelector('[aria-label="Renamed"]'))`, false),
      "the new name on the wheel",
    );
    console.log("renamed slot shows at the next wheel open, no restart, settings still open");
    await tap("esc");

    const saved = fs.readFileSync(CONFIG_PATH);
    const config = JSON.parse(saved.toString("utf8"));
    const invalid = structuredClone(config);
    invalid.sets[0].slots = [];
    const refused = await evaluate(invokeText("save_config", { config: invalid }), true);
    if (!refused.startsWith("rejected")) throw new Error("An invalid config was saved");
    expectUnchanged(saved, "an invalid save");
    console.log(`invalid config ${refused}, file byte-identical`);

    const valid = structuredClone(config);
    valid.sets[0].name = "From wheel";
    for (const [command, args] of [
      ["save_config", { config: valid }],
      ["get_config", {}],
    ]) {
      const denied = await evaluate(invokeText(command, args), false);
      if (!/^rejected.*not allowed/i.test(denied)) {
        throw new Error(`${command} from the wheel page: ${denied}`);
      }
      console.log(`${command} from the wheel page ${denied}`);
    }
    expectUnchanged(saved, "a save from the wheel page");

    await checkCloseSaves();
  } finally {
    stopChild(child);
    fs.writeFileSync(CONFIG_PATH, original);
    console.log("config.json restored");
  }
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

// Writes the samples with their median and 95th percentile, and returns the median.
function report(name, samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const med = median(sorted);
  const lines = [
    ...samples.map((ms) => `ms=${ms}`),
    `median=${med}`,
    `p95=${percentile95(sorted)}`,
    "",
  ];
  fs.writeFileSync(path.join(OUT_DIR, name), lines.join("\n"), "utf8");
  console.log(`${name}: ${lines.join(" ").trim()}`);
  return med;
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

    const med = report("speed.txt", samples);
    if (med > MEDIAN_LIMIT_MS) {
      throw new Error(`Median paint latency ${med} ms exceeds limit of ${MEDIAN_LIMIT_MS} ms`);
    }

    await openNotepad(await captureMenu(offset));
    await measureSelection();
  } catch (err) {
    console.log(readLog().slice(initialOffset).split("\n").slice(-12).join("\n"));
    runPs1(SCREEN_PS1, [path.join(OUT_DIR, "desktop-failed.png")]);
    throw err;
  } finally {
    stopChild(textBox);
    stopChild(child);
  }

  // The single-instance lock and the debugging port free up once the first run is gone.
  await sleep(2000);
  await checkSettings();
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exitCode = 1;
});
