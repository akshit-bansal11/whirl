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

// Loads wheel.wasm once, whatever the number of wheels. options.surface takes the pointer and the
// keys in place of the canvas: an element whose children lie exactly over it.
export async function createWheel(canvas, options = {}) {
  loading ??= load().catch((error) => {
    loading = undefined;
    throw error;
  });
  const { wasm, fonts } = await loading;
  const handle = lend(wasm, fonts[0], (a, an) => lend(wasm, fonts[1], (b, bn) => wasm.whirl_new(options.kind === "files" ? 1 : 0, a, an, b, bn)));
  const context = canvas.getContext("2d");
  const surface = options.surface ?? canvas;
  const events = new AbortController();
  const decoder = new TextDecoder(), encoder = new TextEncoder();
  let size = 0, timer = 0, current, gone = false, press = null;
  let queued = 0, waiting = [], picked = null;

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

  // A handler only notes what happened. Of several moves of the pointer the last one counts.
  function send(command) {
    if (gone) return;
    if (command.t === "pointer" && waiting.at(-1)?.t === "pointer") waiting.pop();
    waiting.push(command);
    soon();
  }

  // Sends what is waiting, carries out what is due, paints once, and tells the page.
  function refresh() {
    queued = 0;
    if (gone) return;
    clearTimeout(timer);
    for (const command of waiting.splice(0)) {
      lend(wasm, encoder.encode(JSON.stringify(command)), (at, length) => wasm.whirl_send(handle, at, length));
      take();
    }
    const next = wasm.whirl_tick(handle);
    const from = performance.now();
    // Nothing is drawn when the picture would be what it was.
    const at = wasm.whirl_draw(handle, size);
    if (at) {
      // Only now, with the new picture at hand: setting a width clears the canvas.
      if (canvas.width !== size) canvas.width = canvas.height = size;
      const pixels = new Uint8ClampedArray(wasm.memory.buffer, at, size * size * 4);
      context.putImageData(new ImageData(pixels, size, size), 0, 0);
      canvas.dataset.draws = 1 + Number(canvas.dataset.draws ?? 0);
      canvas.dataset.ms = (performance.now() - from).toFixed(1);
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

  function fit() {
    const side = Math.round((canvas.clientWidth || SIZE) * Math.min(devicePixelRatio || 1, 2));
    if (side === size || side < 1) return;
    size = Math.min(side, 4096);
    soon();
  }

  // The event's place in the wheel's units. offsetX and offsetY are in the element's own flat
  // coordinates, whatever its angle in space.
  const at = (event) => {
    const scale = SIZE / (event.target.clientWidth || SIZE);
    return { x: event.offsetX * scale, y: event.offsetY * scale };
  };
  const on = (name, then, more) => surface.addEventListener(name, then, { signal: events.signal, ...more });
  const setFiles = (files) => send({ t: "files", files: Array.from(files, ({ name, size: bytes }) => ({ name, size: bytes })) });
  const tap = (place) => {
    send({ t: "pointer", ...place });
    send({ t: "press", ...place });
  };
  // Further than this is a drag or a swipe, and neither picks a place.
  const moved = (event) => Math.hypot(event.clientX - press.x, event.clientY - press.y) >= 10;

  on("pointermove", (event) => {
    if (press && !press.gone && moved(event)) {
      press.gone = true;
      if (event.pointerType !== "touch") {
        send({ t: "left" });
        send({ t: "release" });
      }
    }
    if (event.pointerType === "touch") {
      if (!press?.gone) return;
      // Fingers to the left bring the next page.
      send({ t: "swipe", ...press.place, notches: (press.x - event.clientX) / NOTCH });
    } else if (!press?.gone) send({ t: "pointer", ...at(event) });
  });
  on("pointerleave", (event) => {
    if (event.pointerType !== "touch") send({ t: "left" });
  });
  on("pointerdown", (event) => {
    if (event.button !== 0) return;
    press = { x: event.clientX, y: event.clientY, place: at(event), gone: false };
    // A finger picks when it is lifted: until then it may be a swipe or a scroll.
    if (event.pointerType === "touch") return;
    if (!current.open) send({ t: "reset" });
    else tap(press.place);
  });
  on("pointerup", (event) => {
    if (event.button !== 0 || !press) return;
    const was = press;
    press = null;
    if (was.gone) return;
    if (event.pointerType === "touch") {
      if (!current.open) return void send({ t: "reset" });
      tap(was.place);
    }
    send({ t: "release" });
  });
  on("pointercancel", () => {
    press = null;
    send({ t: "left" });
    send({ t: "release" });
  });
  on("contextmenu", (event) => {
    if (!current.open) return;
    event.preventDefault();
    send({ t: "secondary" });
  });
  on("wheel", (event) => {
    // Up and down always scroll the page.
    if (!current.open || event.ctrlKey || Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return;
    event.preventDefault();
    send({ t: "swipe", ...at(event), notches: event.deltaX / (event.deltaMode === 0 ? NOTCH : 3) });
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
  on("focusin", () => send({ t: "focus", on: true }));
  on("focusout", () => send({ t: "focus", on: false }));
  on("dragover", (event) => {
    event.preventDefault();
    send({ t: "pointer", ...at(event) });
  });
  on("dragleave", () => send({ t: "left" }));
  // Files from the system: only their names and sizes are looked at. Anything else that is dragged
  // is the page's, which calls point and drop.
  on("drop", (event) => {
    const files = event.dataTransfer?.files;
    if (!files?.length) return;
    event.preventDefault();
    setFiles(files);
  });

  canvas.tabIndex = 0;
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
    units: at,
    open: (index) => send({ t: "open", index }),
    reset: () => send({ t: "reset" }),
    // The wheel it was made as, after it has held files.
    home: () => send({ t: "home" }),
    // { icon, weight, places }: the app's own settings. Any subset.
    setLook: (look) => send({ t: "look", ...look }),
    setFiles,
    // Rests the pointer at a place of the wheel, in its 520 units.
    point: (x, y) => send({ t: "pointer", x, y }),
    // Lets a dragged file go at a place, in the same units.
    drop(x, y) {
      send({ t: "pointer", x, y });
      send({ t: "drop", x, y });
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
