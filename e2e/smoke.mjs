import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const EXE = path.resolve("target/release/whirl.exe");
const OUT_DIR = path.resolve("e2e/out");
const TAP_PS1 = path.resolve("e2e/tap.ps1");
const SCREEN_PS1 = path.resolve("e2e/screen.ps1");
const SELECTION_PS1 = path.resolve("e2e/selection.ps1");
const MOUSE_PS1 = path.resolve("e2e/mouse.ps1");
const RENAME_PS1 = path.resolve("e2e/settings-rename.ps1");
const LOG_PATH = path.join(process.env.APPDATA ?? "", "Whirl", "logs", "whirl.log");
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

async function tap(...keys) {
  for (const key of keys) {
    runPs1(TAP_PS1, [key]);
    await sleep(100);
  }
}

function screen(name) {
  runPs1(SCREEN_PS1, [path.join(OUT_DIR, name)]);
}

async function shot(name) {
  await sleep(400);
  screen(name);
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

  // Close the ring, open Clips (7) and step to Clear all. A hold that ran by accident here would
  // only empty the runner's clipboard history.
  await tap("down", "7", "right");
  // Enter is held down here and released long before the hold could complete.
  const from = readLog().length;
  runPs1(TAP_PS1, ["enter", "-Phase", "down"]);
  await waitForMatch(from, /state .*holding=1/, 3000, "a hold");
  screen("hold.png");
  runPs1(TAP_PS1, ["enter", "-Phase", "up"]);
  await waitForMatch(from, /state .*holding=1[\s\S]*state .*holding=0/, 3000, "the hold to end");

  // System (8) has the most slots and the longest labels.
  await tap("down", "8");
  await shot("system-ring.png");

  await tap("esc");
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

function frontWindow() {
  return powershell(
    `Add-Type -Namespace W -Name H -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'; [W.H]::GetForegroundWindow()`,
  );
}

// Printed for the record only: a runner does not promise which window is in front.
function foregroundName() {
  return powershell(
    `Add-Type -Namespace W -Name F -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint id);'; $id = 0; [void][W.F]::GetWindowThreadProcessId([W.F]::GetForegroundWindow(), [ref]$id); (Get-Process -Id $id).ProcessName`,
  );
}

// From an input to the first frame of the ring or page it asked for, as the app measures it.
async function measureViews() {
  const cases = [
    ["ring by hover", /view set=0 ring=Some\(\d\) ms=([\d.]+)/, (x, y) => ["-X", x, "-Y", y]],
    ["ring by click", /view set=0 ring=Some\(\d\) ms=([\d.]+)/, (x, y) => ["-X", x, "-Y", y, "-Click"]],
    ["page by mouse wheel", /view set=1 ring=None ms=([\d.]+)/, () => ["-Turn", "-120"]],
  ];
  for (const [name, pattern, args] of cases) {
    const from = readLog().length;
    await openWheel(from, name);
    const slot = await waitForMatch(from, /state .*System@(-?\d+),(-?\d+);/, 3000, "the slot");
    const asked = readLog().length;
    runPs1(MOUSE_PS1, args(slot.match[1], slot.match[2]));
    const shown = await waitForMatch(asked, pattern, 3000, name);
    console.log(`${name}: ms=${shown.match[1]}`);
    const frames = await waitForMatch(asked, /frames (.*)/, 3000, `frames (${name})`);
    console.log(`${name} frames: ${frames.match[1].trim()}`);
    await tap("esc");
    await waitForMatch(asked, CLOSE_RE, 3000, `close reason= (${name})`);
  }
}

// The second of the two page dots, with the wheel opened at 512,384 on a screen at 100%.
const SECOND_DOT = ["-X", "521", "-Y", "430"];

// A swipe on a touch pad turns one page, and a click on a page dot turns to it.
async function checkPages() {
  const cases = [
    ["page by swipe", ["-Turn", "-30", "-Times", "12"]],
    ["page by dot click", [...SECOND_DOT, "-Click"]],
  ];
  for (const [name, args] of cases) {
    await sleep(DEBOUNCE_GAP_MS);
    runPs1(MOUSE_PS1, ["-X", "512", "-Y", "384"]);
    const from = readLog().length;
    await openWheel(from, name);
    const asked = readLog().length;
    runPs1(MOUSE_PS1, args);
    await waitForMatch(asked, /view set=1 /, 3000, name);
    await sleep(1000);
    const log = readLog().slice(asked);
    const turns = log.match(/view set=/g)?.length ?? 0;
    if (turns !== 1 || CLOSE_RE.test(log)) {
      throw new Error(`${name}: ${turns} page turns\n${log}`);
    }
    await shot(`${name.replaceAll(" ", "-")}.png`);
    await tap("esc");
    await waitForMatch(asked, CLOSE_RE, 3000, `close reason= (${name})`);
    console.log(`pages ok: ${name}`);
  }
}

// The Windows ring (6) lists what is open. Nothing in it is picked.
async function captureWindows(offset) {
  const opened = await openWheel(offset, "windows");
  await tap("6");
  await shot("windows.png");
  await tap("esc");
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
  // a hovered item would open its ring.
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
      await shot("text.png");
      if (!/state .*Search@/.test(readLog().slice(from))) {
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

// A second run of the app, started with the settings window open. The window itself is tested by
// `cargo test`; this checks that the real app opens it and that the wheel sees what it saves.
async function checkSettings() {
  const original = fs.readFileSync(CONFIG_PATH);
  const start = readLog().length;
  const child = spawn(EXE, ["--settings"], { stdio: "ignore" });
  try {
    await waitForMatch(start, READY_RE, 30000, "ready (settings)");
    runPs1(RENAME_PS1, ["Renamed"]);
    await until(
      () => fs.readFileSync(CONFIG_PATH, "utf8").includes('"Renamed"'),
      "the renamed slot in config.json",
    );
    // The settings window is still open here, so this also proves Alt+Q works beside it.
    const renamed = readLog().length;
    await openWheel(renamed, "renamed");
    await waitForMatch(renamed, /state .*Renamed@/, 3000, "the new name on the wheel");
    console.log("renamed slot shows at the next wheel open, no restart, settings still open");
    await tap("esc");
  } finally {
    stopChild(child);
    fs.writeFileSync(CONFIG_PATH, original);
    console.log("config.json restored");
  }
}

// How an item is picked, written into the config before Whirl starts. The first start writes it.
async function setPick(pick) {
  if (!fs.existsSync(CONFIG_PATH)) {
    const from = readLog().length;
    const first = spawn(EXE, [], { stdio: "ignore" });
    try {
      await waitForMatch(from, READY_RE, 30000, "ready (first start)");
    } finally {
      stopChild(first);
    }
    await sleep(2000);
  }
  const config = JSON.parse(fs.readFileSync(CONFIG_PATH, "utf8"));
  fs.writeFileSync(CONFIG_PATH, JSON.stringify({ ...config, pick }));
}

function keys(combo, phase = "both") {
  runPs1(TAP_PS1, [combo, "-Phase", phase]);
}

// Presses and holds the shortcut with the pointer in the middle of where the wheel opens.
async function holdWheel(label) {
  await sleep(DEBOUNCE_GAP_MS);
  runPs1(MOUSE_PS1, ["-X", "512", "-Y", "384"]);
  const from = readLog().length;
  keys("alt+q", "down");
  await waitForMatch(from, PAINTED_RE, 3000, `painted session= (${label})`);
  return from;
}

async function pointAt(from, label, pattern, extra = []) {
  const found = await waitForMatch(from, new RegExp(`state .*${label}@(-?\\d+),(-?\\d+);`), 3000, label);
  const asked = readLog().length;
  runPs1(MOUSE_PS1, ["-X", found.match[1], "-Y", found.match[2], ...extra]);
  await waitForMatch(asked, pattern, 3000, `the pointer on ${label}`);
}

// A held shortcut repeats. A repeat neither closes the open wheel nor, once it is closed, opens
// another, and a new press right after letting go still opens one.
async function checkRepeat(label, reset) {
  await sleep(DEBOUNCE_GAP_MS);
  runPs1(MOUSE_PS1, ["-X", "512", "-Y", "384"]);
  const from = readLog().length;
  const repeat = (ms) =>
    runPs1(TAP_PS1, ["alt+q", "-Phase", "down", "-Repeat", ms, ...(reset ? ["-Reset"] : [])]);
  const count = (pattern) => readLog().slice(from).match(pattern)?.length ?? 0;
  const expect = async (opens, closes, step) => {
    await sleep(500);
    if (count(/open mode=/g) !== opens || count(/close reason=/g) !== closes) {
      throw new Error(`repeat ${label}: ${step}\n${readLog().slice(from)}`);
    }
  };

  repeat("2000");
  await expect(1, 0, "the held shortcut");
  // The middle closes a wheel with no ring open.
  runPs1(MOUSE_PS1, ["-X", "512", "-Y", "384", "-Click"]);
  await expect(1, 1, "a click in the middle");
  repeat("1000");
  await expect(1, 1, "still held after the close");
  console.log(`repeat ok: ${label}, repeats ignored=${count(/hotkey repeat ignored/g)}`);
  keys("alt+q", "up");
  keys("alt+q", "down");
  await expect(2, 1, "pressed again at once");
  runPs1(MOUSE_PS1, ["-X", "512", "-Y", "384", "-Click"]);
  keys("alt+q", "up");
  await waitForMatch(from, /close reason=[\s\S]*close reason=/, 3000, `the second close (${label})`);
}

// The wheel closed for `reason`, and Notepad was started `runs` times.
async function expectPick(from, name, reason, runs, before) {
  const closed = await waitForMatch(from, CLOSE_RE, 3000, `close reason= (${name})`);
  await sleep(1500);
  const log = readLog().slice(from);
  const ran = log.match(/run kind=/g)?.length ?? 0;
  if (closed.match[1] !== reason || ran !== runs) {
    throw new Error(`${name}: close reason=${closed.match[1]}, ran ${ran} times\n${log}`);
  }
  const started = notepadIds().filter((id) => !before.has(id));
  if (runs > 0 && started.length !== 1) {
    throw new Error(`${name}: ${started.length} Notepads started`);
  }
  for (const id of started) {
    process.kill(id);
  }
  console.log(`quick ok: ${name}`);
}

// Quick mode, the default: the shortcut is held, and letting go picks.
async function checkQuick() {
  await setPick("quick");
  // Selected text in the window in front makes the wheel the text wheel, which has no Apps. What
  // comes to the front when the settings window goes differs by Windows, so every window is put away.
  powershell("(New-Object -ComObject Shell.Application).MinimizeAll()");
  await sleep(1000);
  console.log(`quick check, in front: ${foregroundName()}`);
  const start = readLog().length;
  const child = spawn(EXE, [], { stdio: "ignore" });
  const none = () => new Set(notepadIds());
  try {
    await waitForMatch(start, READY_RE, 30000, "ready (quick)");

    let from = readLog().length;
    keys("alt+q");
    await expectPick(from, "a quick tap", "release", 0, none());

    from = await holdWheel("middle");
    keys("alt+q", "up");
    await expectPick(from, "let go in the middle", "release", 0, none());

    // Point at Apps, then at Notepad in its ring. Q alone is let go first.
    let before = none();
    from = await holdWheel("point");
    await pointAt(from, "Apps", /state .*ring=Some\(0\)/);
    await pointAt(from, "Notepad", /state .*kid=Some\(0\)/);
    keys("q", "up");
    keys("alt", "up");
    await expectPick(from, "let go on an item", "run", 1, before);

    // A number typed with Alt down, then Alt let go first.
    before = none();
    from = await holdWheel("keys");
    keys("1");
    await waitForMatch(from, /state .*ring=Some\(0\) on=\S+ kid=Some\(0\)/, 3000, "the ring by key");
    keys("alt", "up");
    keys("q", "up");
    await expectPick(from, "an item chosen by keys", "run", 1, before);

    // Escape with Alt held is Windows' Alt+Esc, which switches windows unless the wheel takes it.
    const others = [spawn("notepad.exe"), spawn("notepad.exe")];
    try {
      await sleep(2000);
      const front = frontWindow();
      from = await holdWheel("escape");
      keys("esc");
      const closed = await waitForMatch(from, CLOSE_RE, 3000, "close reason= (escape)");
      keys("alt+q", "up");
      await sleep(1000);
      const after = frontWindow();
      if (closed.match[1] !== "esc" || after !== front) {
        throw new Error(
          `Escape while holding: reason=${closed.match[1]}, front ${front} then ${after}\n${readLog().slice(from)}`,
        );
      }
      console.log(`quick ok: Escape while holding, front=${front}`);
    } finally {
      for (const other of others) {
        stopChild(other);
      }
    }

    before = none();
    from = await holdWheel("click");
    await pointAt(from, "Apps", /state .*ring=Some\(0\)/);
    await pointAt(from, "Notepad", /run kind=open/, ["-Click"]);
    keys("alt+q", "up");
    await expectPick(from, "a click while holding", "run", 1, before);

    // Resting on a page dot turns to it while the shortcut is held.
    from = await holdWheel("dot");
    const asked = readLog().length;
    runPs1(MOUSE_PS1, SECOND_DOT);
    await sleep(500);
    // A turn by the dwell timer is no timed input, so only the state line tells.
    await waitForMatch(asked, /state .*set=more /, 3000, "a page by resting on its dot");
    keys("esc");
    await waitForMatch(from, CLOSE_RE, 3000, "close reason= (dot)");
    keys("alt+q", "up");
    console.log("quick ok: rest on a page dot");

    await checkRepeat("quick", false);
    await checkRepeat("quick, with another key between", true);
  } catch (err) {
    console.log(readLog().slice(start).split("\n").slice(-20).join("\n"));
    console.log(`in front: ${foregroundName()}`);
    screen("quick-failed.png");
    throw err;
  } finally {
    keys("alt+q", "up");
    stopChild(child);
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
  // The runs below tap the shortcut and go on, so the wheel has to stay.
  await setPick("manual");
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

    await shot("wheel.png");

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

    console.log(`first open after start: ms=${samples[0]}`);
    const med = report("speed.txt", samples);
    if (med > MEDIAN_LIMIT_MS) {
      throw new Error(`Median paint latency ${med} ms exceeds limit of ${MEDIAN_LIMIT_MS} ms`);
    }

    await captureMenu(offset);
    await measureViews();
    await checkPages();
    await openNotepad(readLog().length);
    await measureSelection();
    await checkRepeat("manual", true);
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
  await sleep(2000);
  await checkQuick();
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exitCode = 1;
});
