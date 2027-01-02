// Page start: the words, the three wheels and the file cards. The small interactions are ui.js,
// the 3D is stage.js, and the page is whole without either.
const $ = (id) => document.getElementById(id);
const words = JSON.parse($("whirl-i18n").textContent);
const text = (key, vars = {}) => {
  let s = key.split(".").reduce((o, k) => o?.[k], words) ?? "";
  for (const [k, v] of Object.entries(vars)) s = s.replaceAll("{" + k + "}", v);
  return s;
};
const root = document.documentElement;
const still = matchMedia("(prefers-reduced-motion: reduce)");

// There is one wheel. The model draws it wherever the page is; the flat canvas moves to the slot
// of the scene in view, with the words of that scene beside it.
const canvas = $("hero-wheel");
const heroSays = $("hero-output"), filesSays = $("files-output"), finalSays = $("final-output"), toggle = $("hero-toggle");
const SLOTS = { hero: heroSays, file: filesSays, install: finalSays };
let at = "hero";
const says = () => SLOTS[at] ?? heroSays;
toggle.classList.add("is-waiting");

// The model, once it runs. The stage puts has-3d on the root while it shows the model.
let stage = null;
const solid = () => stage && root.classList.contains("has-3d");

// Until the wheel is there, its canvas shows the picture of it resting.
let live = false;
const poster = new Image();
function picture() {
  if (live || !poster.naturalWidth) return;
  canvas.width = canvas.height = poster.naturalWidth;
  canvas.getContext("2d")?.drawImage(poster, 0, 0);
  stage?.touch(canvas);
}
poster.addEventListener("load", picture);
poster.src = document.querySelector(".poster").dataset.src;

function show(words) {
  says().textContent = words;
  says().classList.add("is-said");
}

const said = (item, fallback) => words.actions?.[item.id] ?? text(fallback, { label: item.label });

const pages = $("files-pages"), chips = [...document.querySelectorAll(".file-chip")];
const result = $("result-card"), resultName = $("result-name");
const NAMES = { photo: "photo.jpg", pdf: "report.pdf", video: "video.mp4", three: "photo-1.jpg" };
const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};
let wheel = null, failed = false, held = null;

const press = (preset) => {
  for (const c of chips) c.setAttribute("aria-pressed", c.dataset.preset === preset);
};
function changed(state) {
  // What the wheel announces is for screen readers; only the page's own answers are shown.
  if (state.announcement) {
    says().textContent = state.announcement;
    says().classList.remove("is-said");
  }
  toggle.setAttribute("aria-expanded", state.open);
  toggle.textContent = text(state.open ? "ui.closeWheelBtn" : "ui.openWheelBtn");
  const count = at === "file" && held && state.pages > 1 ? state.pages : 0;
  if (pages.childElementCount !== count) {
    pages.replaceChildren(...Array.from({ length: count }, (_, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "btn";
      b.textContent = text("ui.page", { n: i + 1 });
      b.addEventListener("click", () => wheel?.page(i));
      return b;
    }));
  }
  [...pages.children].forEach((b, i) => b.setAttribute("aria-pressed", i === state.page));
  stage?.touch(canvas);
}
// A format picked gives the file's name with the new ending, as a card. Nothing is converted.
function picked(item) {
  const converting = at === "file" && held;
  const answer = said(item, converting ? "ui.pickedFile" : "ui.picked");
  show(answer);
  // A pick closes the wheel. Here it comes back, so that the scene does not end on an empty dish.
  if (converting) setTimeout(() => {
    if (at !== "file" || held === null || wheel.state().open) return;
    wheel.open(0);
    show(answer);
  }, 900);
  if (!converting || !/^[A-Z0-9]{2,5}$/.test(item.label)) return;
  resultName.textContent = NAMES[held].replace(/\.\w+$/, "." + item.label.toLowerCase());
  result.classList.remove("is-empty");
}
// A press before the wheel is there is answered too.
function ready() {
  if (!wheel) show(text(failed ? "ui.noWheel" : "ui.loading"));
  return Boolean(wheel);
}
// keep: the scene brings the file itself, and the last answer stays.
function hold(preset, keep) {
  held = preset;
  if (!keep) {
    result.classList.add("is-empty");
    resultName.textContent = "";
  }
  press(preset);
}
function hand(preset, keep) {
  if (!ready()) return;
  hold(preset, keep);
  wheel.setFiles(PRESETS[preset]);
}
// The wheel of the shortcut again, as it was made.
function home(keep) {
  hold(null, keep);
  wheel?.home();
  pages.replaceChildren();
}

// A wheel that cannot be loaded leaves the picture, and says so. Never rejects.
const made = import("./wheel.js")
  .then(({ createWheel }) => {
    live = true;
    return createWheel(canvas, { kind: "everyday", onChange: changed, onPick: picked });
  })
  .then((w) => {
    wheel = w;
    canvas.setAttribute("role", "application");
    canvas.tabIndex = 0;
    canvas.dataset.live = "true";
    // The wheel has fetched its face; file names and hashes may use it now.
    root.classList.add("has-mono");
    toggle.classList.remove("is-waiting");
    if (!w.state().open) w.open(0);
    if (at === "file") hand("photo", true);
    return w;
  })
  .catch((error) => {
    live = false;
    failed = true;
    picture();
    show(text("ui.noWheel"));
    console.warn(error);
    return null;
  });

// A script that fails to load or to start leaves an ordinary page.
import("./ui.js")
  .then(({ interactions }) => interactions({ text, setLook: (look) => stage?.setLook(look) }))
  .catch((error) => console.warn(error));

import("./stage.js")
  .then(({ startStage }) => {
    const canvas3d = $("stage");
    stage = startStage({ canvas: canvas3d, wheel: made, sections: [...document.querySelectorAll("[data-scene]")], text });
    if (!stage) return;
    root.classList.add("has-stage");
    if (canvas.width) stage.touch(canvas);
    stage.onDrop(() => (dropped = true));
    // A stage that gives up hides its canvas: the page is then the flat one.
    new MutationObserver(() => {
      if (canvas3d.style.display !== "none") return;
      stage = null;
      root.classList.remove("has-stage");
    }).observe(canvas3d, { attributes: true, attributeFilter: ["style"] });
  })
  .catch((error) => console.warn(error));

for (const radio of document.querySelectorAll('input[name="view"]')) {
  radio.addEventListener("change", () => {
    const flat = radio.value === "flat";
    root.classList.toggle("is-flat", flat);
    stage?.setFlat(flat);
  });
}

// The scene in the middle of the window takes the wheel.
const middle = new IntersectionObserver((list) => {
  for (const e of list) {
    if (!e.isIntersecting) continue;
    const was = at;
    at = e.target.dataset.scene;
    if (was === at) continue;
    if (was === "file") home(true);
    const slot = e.target.querySelector("[data-slot]");
    if (slot) {
      const focused = document.activeElement === canvas;
      slot.append(canvas);
      if (focused) canvas.focus({ preventScroll: true });
    }
    if (at === "file" && wheel) hand("photo", true);
    if (at === "install" && wheel && !wheel.state().open) wheel.open(0);
  }
}, { rootMargin: "-50% 0px -49% 0px" });
for (const s of document.querySelectorAll("[data-scene]")) middle.observe(s);

const flip = () => {
  if (!wheel) return;
  if (wheel.state().open) wheel.close();
  else wheel.open(0);
};
toggle.addEventListener("click", () => {
  flip();
  if (wheel?.state().open) canvas.focus({ preventScroll: true });
});
addEventListener("keydown", (e) => {
  if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyQ") {
    e.preventDefault();
    flip();
  } else if (e.key === "Escape" && !e.defaultPrevented && wheel?.state().open) wheel.close();
});
$("files-reset").addEventListener("click", () => home());

// A card is chosen by a press, or dragged onto the wheel. The model draws the card in the hand
// and drops it itself; without the model, a flat one follows the pointer and tilts with its speed.
const ghost = $("drag-ghost");
let drag = null, dragged = false, dropped = false;
for (const c of chips) {
  c.addEventListener("click", () => { if (!dragged) hand(c.dataset.preset); });
  c.addEventListener("pointerdown", (e) => {
    dragged = false;
    if (e.button === 0) drag = { card: c, x: e.clientX, y: e.clientY, last: e.clientX };
  });
}
addEventListener("pointermove", (e) => {
  if (!drag) return;
  const preset = drag.card.dataset.preset;
  if (!dragged) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) <= 4 || !ready()) return;
    dragged = true;
    if (solid()) hold(preset);
    else hand(preset);
    ghost.textContent = drag.card.querySelector(".chip-name").textContent;
    ghost.classList.toggle("is-hidden", Boolean(solid()));
  }
  if (solid()) return stage.hold(preset, e.clientX, e.clientY);
  const tilt = still.matches ? 0 : Math.max(-14, Math.min(14, (e.clientX - drag.last) * 0.8));
  drag.last = e.clientX;
  ghost.style.transform = `translate(${e.clientX}px, ${e.clientY}px) translate(-50%, -50%) rotate(${tilt}deg)`;
});
// A drag given up is let go far from the wheel.
function release(x, y) {
  if (drag && dragged) {
    if (solid()) {
      dropped = false;
      stage.hold(null, x, y);
      if (!dropped) home();
    } else if (wheel) {
      const r = canvas.getBoundingClientRect();
      if (x >= r.left && y >= r.top && x <= r.right && y <= r.bottom) wheel.dropAt(x - r.left, y - r.top);
    }
  }
  drag = null;
  ghost.classList.add("is-hidden");
}
addEventListener("pointerup", (e) => release(e.clientX, e.clientY));
addEventListener("pointercancel", () => release(-1e4, -1e4));
