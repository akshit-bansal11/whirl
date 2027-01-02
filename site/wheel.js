// The wheel of the app on a canvas: wheel.wasm draws it and decides everything; this file hands it
// what happens and shows what comes back.
const SIZE = 520;
// A finger or touch pad that moved this far sideways is one notch of a swipe.
const NOTCH = 100;
const KEYS = new Set(["Escape", "Enter", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown", "Backspace"]);

let loading;

// The few calls of WASI that Rust's library makes here. Any other answers "not supported".
function imports(memory) {
  const view = () => new DataView(memory().buffer);
  const bytes = (at, length) => new Uint8Array(memory().buffer, at, length);
  const calls = {
    clock_time_get(id, precision, out) {
      const ms = id === 0 ? Date.now() : performance.now();
      view().setBigUint64(out, BigInt(Math.round(ms * 1000)) * 1000n, true);
      return 0;
    },
    random_get(at, length) {
      for (let i = 0; i < length; i += 65536) crypto.getRandomValues(bytes(at + i, Math.min(65536, length - i)));
      return 0;
    },
    environ_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return 0;
    },
    environ_get: () => 0,
    fd_write(fd, list, count, written) {
      let total = 0;
      for (let i = 0; i < count; i++) total += view().getUint32(list + i * 8 + 4, true);
      view().setUint32(written, total, true);
      return 0;
    },
    // No folder is open to the module.
    fd_prestat_get: () => 8,
    proc_exit(code) {
      throw new Error("wheel.wasm ended: " + code);
    },
  };
  return { wasi_snapshot_preview1: new Proxy(calls, { get: (all, name) => all[name] ?? (() => 52) }) };
}

async function load() {
  const get = async (path) => {
    const response = await fetch(new URL(path, import.meta.url));
    if (!response.ok) throw new Error(path + ": " + response.status);
    return response.arrayBuffer();
  };
  const [code, mono, ui] = await Promise.all([get("wheel.wasm"), get("fonts/CascadiaMono.ttf"), get("fonts/selawk.ttf")]);
  let wasm;
  const { instance } = await WebAssembly.instantiate(code, imports(() => wasm.memory));
  wasm = instance.exports;
  wasm._initialize?.();
  return { wasm, fonts: [new Uint8Array(mono), new Uint8Array(ui)] };
}

// Hands `data` to the module for the length of one call.
function lend(wasm, data, call) {
  const at = wasm.whirl_alloc(data.length);
  new Uint8Array(wasm.memory.buffer, at, data.length).set(data);
  try {
    return call(at, data.length);
  } finally {
    wasm.whirl_free(at, data.length);
  }
}

// Loads wheel.wasm once, whatever the number of wheels.
export async function createWheel(canvas, options = {}) {
  loading ??= load().catch((error) => {
    loading = undefined;
    throw error;
  });
  const { wasm, fonts } = await loading;
  const handle = lend(wasm, fonts[0], (a, an) => lend(wasm, fonts[1], (b, bn) => wasm.whirl_new(options.kind === "files" ? 1 : 0, a, an, b, bn)));
  const context = canvas.getContext("2d");
  const events = new AbortController();
  const decoder = new TextDecoder(), encoder = new TextEncoder();
  let size = 0, timer = 0, current, gone = false, touch = null;
  let queued = 0, picked = null;

  const read = () => {
    const at = wasm.whirl_state(handle);
    return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, at, wasm.whirl_state_len(handle))));
  };

  // Reads the state, which is cheap. A pick is told once, so it is kept until it is passed on.
  function take() {
    const { pick, ...state } = read();
    current = state;
    if (pick) picked = pick;
  }

  // One picture at most in each frame of the screen, and none inside an event's handler.
  function soon() {
    if (!gone) queued ||= requestAnimationFrame(refresh);
  }

  // Carries out what is due, paints, and tells the page.
  function refresh() {
    queued = 0;
    if (gone) return;
    clearTimeout(timer);
    const next = wasm.whirl_tick(handle);
    // Nothing is drawn when the picture would be what it was.
    const at = wasm.whirl_draw(handle, size);
    if (at) {
      // Only now, with the new picture at hand: setting a width clears the canvas.
      if (canvas.width !== size) canvas.width = canvas.height = size;
      const pixels = new Uint8ClampedArray(wasm.memory.buffer, at, size * size * 4);
      context.putImageData(new ImageData(pixels, size, size), 0, 0);
    }
    take();
    // After a picture, look again in the next frame: it may have asked for another.
    if (at) soon();
    else if (next >= 0) timer = setTimeout(soon, Math.max(next, 1));
    if (at) options.onChange?.(current);
    // After onChange, so that what the page says of a pick is the last word.
    const pick = picked;
    picked = null;
    if (pick) options.onPick?.(pick);
  }

  function send(command) {
    if (gone) return false;
    const taken = lend(wasm, encoder.encode(JSON.stringify(command)), (at, length) => wasm.whirl_send(handle, at, length)) === 1;
    take();
    soon();
    return taken;
  }

  function fit() {
    const side = Math.round((canvas.clientWidth || SIZE) * Math.min(devicePixelRatio || 1, 2) * (canvas.dataset.zoom || 1));
    if (side === size || side < 1) return;
    size = Math.min(side, 4096);
    soon();
  }

  // A place on the screen in the wheel's units.
  function point(x, y) {
    const box = canvas.getBoundingClientRect();
    return { x: ((x - box.left) * SIZE) / box.width, y: ((y - box.top) * SIZE) / box.height };
  }
  const at = (event) => point(event.clientX, event.clientY);
  const on = (name, then, more) => canvas.addEventListener(name, then, { signal: events.signal, ...more });
  const setFiles = (files) => send({ t: "files", files: Array.from(files, ({ name, size: bytes }) => ({ name, size: bytes })) });
  const press = (event) => {
    send({ t: "pointer", ...at(event) });
    send({ t: "press", ...at(event) });
  };

  on("pointermove", (event) => {
    if (event.pointerType !== "touch") send({ t: "pointer", ...at(event) });
    else if (touch) {
      const moved = event.clientX - touch.x;
      if (Math.abs(moved) < 10) return;
      touch.swiped = true;
      // Fingers to the left bring the next page.
      send({ t: "swipe", ...point(touch.x, touch.y), notches: -moved / NOTCH });
    }
  });
  on("pointerleave", (event) => {
    if (event.pointerType !== "touch") send({ t: "left" });
  });
  on("pointerdown", (event) => {
    if (event.button !== 0) return;
    // A finger picks when it is lifted: until then it may be a swipe or a scroll.
    if (event.pointerType === "touch") touch = { x: event.clientX, y: event.clientY, swiped: false };
    else if (!current.open) send({ t: "reset" });
    else press(event);
  });
  on("pointerup", (event) => {
    if (event.button !== 0) return;
    if (event.pointerType === "touch") {
      if (!touch || touch.swiped) return void (touch = null);
      touch = null;
      if (!current.open) return void send({ t: "reset" });
      press(event);
    }
    send({ t: "release" });
  });
  on("pointercancel", () => {
    touch = null;
    send({ t: "release" });
  });
  on("contextmenu", (event) => {
    if (!current.open) return;
    event.preventDefault();
    send({ t: "secondary" });
  });
  on("wheel", (event) => {
    // Up and down always scroll the page.
    if (event.ctrlKey || Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return;
    const notches = event.deltaX / (event.deltaMode === 0 ? NOTCH : 3);
    if (send({ t: "swipe", ...at(event), notches })) event.preventDefault();
  }, { passive: false });
  on("keydown", (event) => {
    const { key, repeat } = event;
    if (event.ctrlKey || event.metaKey || event.altKey || !(KEYS.has(key) || key.length === 1)) return;
    if (!current.open) {
      if (key !== "Enter" && key !== " ") return;
      event.preventDefault();
      send({ t: "reset" });
      return;
    }
    event.preventDefault();
    send({ t: "key", key, repeat });
  });
  on("keyup", (event) => send({ t: "keyup", key: event.key }));
  on("focus", () => send({ t: "focus", on: true }));
  on("blur", () => send({ t: "focus", on: false }));
  on("dragover", (event) => {
    event.preventDefault();
    send({ t: "pointer", ...at(event) });
  });
  on("dragleave", () => send({ t: "left" }));
  // Files from the system: only their names and sizes are looked at. Anything else that is dragged
  // is the page's, which calls dropAt.
  on("drop", (event) => {
    const files = event.dataTransfer?.files;
    if (!files?.length) return;
    event.preventDefault();
    setFiles(files);
  });

  canvas.tabIndex = Math.max(canvas.tabIndex, 0);
  canvas.style.touchAction = "pan-y";
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) send({ t: "animate", on: false });
  const resized = new ResizeObserver(fit);
  resized.observe(canvas);
  fit();
  // The first picture is there when the wheel is handed over.
  take();
  cancelAnimationFrame(queued);
  refresh();

  return {
    canvas,
    // Paints what is on the canvas once more.
    draw() {
      size = 0;
      fit();
    },
    open: (index) => void send({ t: "open", index }),
    close: () => void send({ t: "close" }),
    page: (index) => void send({ t: "page", index }),
    reset: () => void send({ t: "reset" }),
    // The wheel it was made as, after it has held files.
    home: () => void send({ t: "home" }),
    // { icon, weight, places }: the app's own settings. Any subset.
    setLook: (look) => void send({ t: "look", ...look }),
    // A press at a place in the wheel's 520 units, as a pointer on the canvas would.
    press(x, y) {
      if (!current.open) return void send({ t: "reset" });
      send({ t: "pointer", x, y });
      send({ t: "press", x, y });
    },
    release: () => void send({ t: "release" }),
    leave: () => void send({ t: "left" }),
    setFiles: (files) => void setFiles(files),
    // Rests the pointer at a place of the wheel, in its 520 units.
    point: (x, y) => void send({ t: "pointer", x, y }),
    // A place on the canvas, in CSS pixels from its top left.
    dropAt(x, y) {
      const scale = SIZE / canvas.getBoundingClientRect().width;
      const place = { x: x * scale, y: y * scale };
      send({ t: "pointer", ...place });
      send({ t: "drop", ...place });
    },
    state: () => ({ ...current }),
    destroy() {
      if (gone) return;
      gone = true;
      clearTimeout(timer);
      cancelAnimationFrame(queued);
      events.abort();
      resized.disconnect();
      wasm.whirl_destroy(handle);
    },
  };
}
