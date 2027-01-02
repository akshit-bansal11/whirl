// Page start: the words, the three wheels and the format filter.
import { interactions, startScene } from "./scene.js";

const $ = (id) => document.getElementById(id);
const words = JSON.parse($("whirl-i18n").textContent);
const text = (key, vars = {}) => {
  let s = key.split(".").reduce((o, k) => o?.[k], words) ?? "";
  for (const [k, v] of Object.entries(vars)) s = s.replaceAll("{" + k + "}", v);
  return s;
};

const canvases = { hero: $("hero-wheel"), files: $("files-wheel"), final: $("final-wheel") };
const sections = ["top", "wheel", "convert", "formats", "customize", "light", "install"].map($);
const scene = startScene({
  canvas: $("scene"),
  sections,
  slots: { ...canvases, edge: $("edge-slot") },
  layers: [...document.querySelectorAll("[data-layer]")],
  cards: [...document.querySelectorAll(".fly-card")],
});
interactions({ text, filter: $("format-filter"), rows: [...document.querySelectorAll(".format-row")], count: $("format-count"), empty: $("format-empty") });

// Until the wheel is there, its canvas shows the picture of it resting.
const poster = new Image();
const live = new Set();
function still(c) {
  if (live.has(c) || !poster.naturalWidth) return;
  c.width = c.height = poster.naturalWidth;
  c.getContext("2d")?.drawImage(poster, 0, 0);
  scene.touch(c);
}
poster.addEventListener("load", () => Object.values(canvases).forEach(still));
poster.src = document.querySelector(".poster").dataset.src;

// A wheel that cannot be loaded leaves the picture, and the page stays whole.
async function wheel(canvas, options) {
  try {
    const { createWheel } = await import("./wheel.js");
    live.add(canvas);
    const made = await createWheel(canvas, {
      ...options,
      onChange(state) {
        options.onChange?.(state);
        scene.touch(canvas);
      },
    });
    canvas.dataset.live = "true";
    return made;
  } catch (error) {
    live.delete(canvas);
    still(canvas);
    console.warn(error);
    return null;
  }
}

const said = (item, fallback) => words.actions?.[item.id] ?? text(fallback, { label: item.label });

// The first wheel, ready at once.
const heroSays = $("hero-output"), toggle = $("hero-toggle");
let hero = null;
const heroChange = (state) => {
  if (state.announcement) heroSays.textContent = state.announcement;
  toggle.setAttribute("aria-expanded", state.open);
  toggle.textContent = text(state.open ? "ui.closeWheelBtn" : "ui.openWheelBtn");
};
const heroFlip = () => {
  if (!hero) return;
  if (hero.state().open) hero.close();
  else hero.open(0);
};
wheel(canvases.hero, { kind: "everyday", onChange: heroChange, onPick: (item) => (heroSays.textContent = said(item, "ui.picked")) }).then((w) => {
  hero = w;
  if (!w) return;
  toggle.hidden = false;
  if (!w.state().open) w.open(0);
});
toggle.addEventListener("click", () => {
  heroFlip();
  if (hero?.state().open) canvases.hero.focus({ preventScroll: true });
});
addEventListener("keydown", (e) => {
  if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "KeyQ") {
    e.preventDefault();
    heroFlip();
  } else if (e.key === "Escape" && hero?.state().open) hero.close();
});

// The second wheel takes files; the last one comes back beside the download button.
const filesSays = $("files-output"), pages = $("files-pages"), chips = [...document.querySelectorAll(".file-chip")];
const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};
let files = null;
function filesChange(state) {
  if (state.announcement) filesSays.textContent = state.announcement;
  if (pages.childElementCount !== state.pages) {
    pages.replaceChildren(...Array.from({ length: state.pages > 1 ? state.pages : 0 }, (_, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "btn";
      b.textContent = text("ui.page", { n: i + 1 });
      b.addEventListener("click", () => files?.page(i));
      return b;
    }));
  }
  [...pages.children].forEach((b, i) => b.setAttribute("aria-pressed", i === state.page));
}
function hand(preset) {
  files?.setFiles(PRESETS[preset]);
  for (const c of chips) c.setAttribute("aria-pressed", c.dataset.preset === preset);
}
const ready = (node, start) => {
  const near = new IntersectionObserver((list) => {
    if (!list.some((e) => e.isIntersecting)) return;
    near.disconnect();
    start();
  }, { rootMargin: "150% 0px" });
  near.observe(node);
};
ready($("convert"), async () => {
  files = await wheel(canvases.files, { kind: "files", onChange: filesChange, onPick: (item) => (filesSays.textContent = said(item, "ui.pickedFile")) });
  if (files) hand("photo");
});
ready($("install"), async () => {
  const says = $("final-output");
  const w = await wheel(canvases.final, {
    kind: "everyday",
    onChange: (state) => { if (state.announcement) says.textContent = state.announcement; },
    onPick: (item) => (says.textContent = said(item, "ui.picked")),
  });
  if (w && !w.state().open) w.open(0);
});

$("files-reset").addEventListener("click", () => {
  files?.reset();
  for (const c of chips) c.setAttribute("aria-pressed", "false");
});

// A card is chosen by a press, or dragged onto the wheel.
const ghost = $("drag-ghost");
let drag = null, dragged = false;
for (const c of chips) {
  c.addEventListener("click", () => { if (!dragged) hand(c.dataset.preset); });
  c.addEventListener("pointerdown", (e) => {
    dragged = false;
    if (e.button === 0) drag = { card: c, x: e.clientX, y: e.clientY };
  });
}
const drop = () => {
  drag = null;
  ghost.classList.add("is-hidden");
};
addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (!dragged) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) <= 4) return;
    dragged = true;
    hand(drag.card.dataset.preset);
    ghost.textContent = drag.card.querySelector(".chip-name").textContent;
    ghost.classList.remove("is-hidden");
  }
  ghost.style.transform = `translate(${e.clientX}px, ${e.clientY}px) translate(-50%, -50%)`;
});
addEventListener("pointerup", (e) => {
  if (drag && dragged) {
    const r = canvases.files.getBoundingClientRect();
    const x = e.clientX - r.left, y = e.clientY - r.top;
    if (x >= 0 && y >= 0 && x <= r.width && y <= r.height) files?.dropAt(x, y);
  }
  drop();
});
addEventListener("pointercancel", drop);
