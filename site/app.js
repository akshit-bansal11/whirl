// Page start: the words, the wheels and the file plates. The steps of the first screen are
// track.js, the small interactions ui.js, and the page is whole without them.
const $ = (id) => document.getElementById(id);
const words = JSON.parse($("whirl-i18n").textContent);
const text = (key, vars = {}) => {
  let s = key.split(".").reduce((o, k) => o?.[k], words) ?? "";
  for (const [k, v] of Object.entries(vars)) s = s.replaceAll("{" + k + "}", v);
  return s;
};
const root = document.documentElement;
root.classList.add("js");
const live = !matchMedia("(prefers-reduced-motion: reduce)").matches;

const sheet = $("sheet"), canvas = $("wheel"), heroSays = $("hero-output"), filesSays = $("files-output");
const result = $("result-card"), resultName = $("result-name");
const chips = [...document.querySelectorAll(".file-chip")];
const NAMES = { photo: "photo.jpg", pdf: "report.pdf", video: "video.mp4", three: "photo-1.jpg" };
const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};
// The place of Run on the everyday wheel, and one of its items: its ring is the outer one of the
// three sheets.
// Clips: its ring lies low and to the left, where the sheets above cover none of it.
const CLIPS = [142, 260];
let wheel = null, failed = false, held = null;

const press = (preset) => {
  for (const c of chips) c.setAttribute("aria-pressed", c.dataset.preset === preset);
};
function announce(state) {
  // What the wheel announces is for screen readers too.
  if (state.announcement) heroSays.textContent = state.announcement;
}
// A pick closes the wheel. Here it comes back, so that no step ends on an empty place.
const again = (w) => setTimeout(() => { if (!w.state().open) w.open(0); }, 900);
// A format picked gives the file's name with the new ending. Nothing is converted.
function picked(item) {
  const answer = words.actions?.[item.id] ?? text(held ? "ui.pickedFile" : "ui.picked", { label: item.label });
  (held ? filesSays : heroSays).textContent = answer;
  again(wheel);
  if (!held || !/^[A-Z0-9]{2,5}$/.test(item.label)) return;
  resultName.textContent = NAMES[held].replace(/\.\w+$/, "." + item.label.toLowerCase());
  result.classList.remove("is-hidden");
}
// A press before the wheel is there is answered too.
function ready() {
  if (!wheel) filesSays.textContent = text(failed ? "ui.noWheel" : "ui.loading");
  return Boolean(wheel);
}
function hold(preset) {
  held = preset;
  result.classList.add("is-hidden");
  press(preset);
}
function hand(preset) {
  if (!ready()) return;
  hold(preset);
  wheel.setFiles(PRESETS[preset]);
}
// The wheel of the shortcut again, as it was made.
function home() {
  hold(null);
  filesSays.textContent = text("drag.initialResult");
  wheel?.home();
}

// The second wheel is the one of the three sheets, with Clips open; the other two are copies of it.
function split(createWheel) {
  const deck = $("deck"), outer = $("deck-outer");
  const copies = [...deck.querySelectorAll("canvas")].filter((c) => c !== outer);
  const copy = () => {
    for (const c of copies) {
      if (c.width !== outer.width) c.width = c.height = outer.width;
      const context = c.getContext("2d");
      context.clearRect(0, 0, c.width, c.height);
      context.drawImage(outer, 0, 0);
    }
  };
  // Each sheet shows its own ring, and takes the pointer only there.
  const cut = () => {
    const side = outer.clientWidth, k = side / 520, c = side / 2;
    const circle = (r) => `M${c - r * k},${c}a${r * k},${r * k} 0 1,0 ${2 * r * k},0a${r * k},${r * k} 0 1,0 ${-2 * r * k},0Z`;
    const path = (...radii) => `path(evenodd, "${radii.map(circle).join("")}")`;
    [path(260, 175), path(175, 66), path(66)].forEach((p, i) => (deck.children[i].querySelector("canvas").style.clipPath = p));
  };
  new ResizeObserver(cut).observe(outer);
  return createWheel(outer, { surface: deck, onChange: copy, onPick: (item) => { heroSays.textContent = words.actions?.[item.id] ?? ""; } })
    .then((w) => {
      w.point(...CLIPS);
      deck.addEventListener("pointerleave", () => w.point(...CLIPS));
      deck.addEventListener("click", () => setTimeout(() => { if (!w.state().open) { w.open(0); w.point(...CLIPS); } }, 900));
      return w;
    });
}

// A wheel that cannot be loaded leaves the picture, and says so. Never rejects.
const made = import("./wheel.js")
  .then(async ({ createWheel }) => {
    wheel = await createWheel(canvas, { surface: sheet, onChange: announce, onPick: picked });
    canvas.setAttribute("role", "application");
    canvas.dataset.live = "true";
    sheet.querySelector("img.still").remove();
    if (live) await split(createWheel);
    const look = await createWheel($("look-wheel"), { onPick: () => again(look) });
    return look;
  })
  .catch((error) => {
    failed = true;
    filesSays.textContent = heroSays.textContent = text("ui.noWheel");
    console.warn(error);
    return null;
  });

// A script that fails to load or to start leaves an ordinary page.
import("./ui.js")
  .then(({ interactions }) => interactions({
    text,
    setLook: ({ size, ...look }) => made.then((w) => {
      if (size) $("look-wheel").style.transform = `scale(${size / 100})`;
      else w?.setLook(look);
    }),
  }))
  .catch((error) => console.warn(error));

if (live) {
  import("./track.js")
    .then(({ startTrack }) => {
      root.classList.add("live");
      startTrack({
        onStep: () => {},
        // Files are taken and given back only once the page rests, so that nothing is drawn while it scrolls.
        onRest: (step) => {
          if (step === 3 && !held) hand("photo");
          else if (step !== 3 && held) home();
        },
      });
    })
    .catch((error) => console.warn(error));
}

// A plate is chosen by a press, or dragged onto the wheel.
let drag = null, dragged = false;
for (const c of chips) {
  c.addEventListener("click", () => { if (!dragged) hand(c.dataset.preset); });
  c.addEventListener("pointerdown", (e) => {
    dragged = false;
    if (e.button !== 0) return;
    drag = { card: c, x: e.clientX, y: e.clientY };
    // A finger is held by what it went down on: let it go, so that the wheel gets the move.
    if (c.hasPointerCapture(e.pointerId)) c.releasePointerCapture(e.pointerId);
  });
}
addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (!dragged) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) <= 6 || !ready()) return;
    dragged = true;
    hand(drag.card.dataset.preset);
    drag.card.classList.add("is-held");
  }
  drag.card.style.translate = `${e.clientX - drag.x}px ${e.clientY - drag.y}px`;
  if (sheet.contains(e.target)) {
    const { x, y } = wheel.units(e);
    wheel.point(x, y);
  }
});
function release(e) {
  if (drag && dragged) {
    drag.card.classList.remove("is-held");
    drag.card.style.translate = "";
    if (e.type === "pointerup" && sheet.contains(e.target)) {
      const { x, y } = wheel.units(e);
      wheel.drop(x, y);
    } else home();
  }
  drag = null;
}
addEventListener("pointerup", release);
addEventListener("pointercancel", release);

addEventListener("keydown", (e) => {
  if (!(e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyQ") || !wheel) return;
  e.preventDefault();
  wheel.open(0);
  canvas.focus({ preventScroll: true });
});
