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

const canvases = { hero: $("hero-wheel"), files: $("files-wheel"), final: $("final-wheel") };
const heroSays = $("hero-output"), filesSays = $("files-output"), finalSays = $("final-output"), toggle = $("hero-toggle");
toggle.classList.add("is-waiting");

// The model, once it runs. Until then, and without it, the flat wheels are the page's wheels.
let stage = null;
const solid = () => stage && !root.classList.contains("is-flat");

// Until the wheel is there, its canvas shows the picture of it resting.
const poster = new Image();
const live = new Set();
function picture(c) {
  if (live.has(c) || !poster.naturalWidth) return;
  c.width = c.height = poster.naturalWidth;
  c.getContext("2d")?.drawImage(poster, 0, 0);
  stage?.touch(c);
}
poster.addEventListener("load", () => Object.values(canvases).forEach(picture));
poster.src = document.querySelector(".poster").dataset.src;

// A wheel never shown: its first item's ring is the face of the model's outer ring.
const ring = document.createElement("canvas");
async function openRing() {
  const { createWheel } = await import("./wheel.js");
  const made = await createWheel(ring, {
    kind: "everyday",
    onChange(state) {
      if (state.level < 1) return;
      ring.dataset.ready = "true";
      stage?.touch(ring);
    },
  });
  // The first slot, straight up.
  made.point(260, 142);
}
openRing().catch((error) => console.warn(error));

// A script that fails to load or to start leaves an ordinary page.
import("./ui.js")
  .then(({ interactions }) => interactions({ text, setLook: (look) => stage?.setLook(look) }))
  .catch((error) => console.warn(error));

import("./stage.js")
  .then(({ startStage }) => {
    stage = startStage({ canvas: $("stage"), wheel: canvases.hero, ring, sections: [...document.querySelectorAll("[data-scene]")], text });
    if (!stage) return;
    root.classList.add("has-stage");
    for (const c of [...Object.values(canvases), ring]) if (c.width) stage.touch(c);
    $("stage").addEventListener("webglcontextlost", () => {
      stage = null;
      root.classList.remove("has-stage");
    });
  })
  .catch((error) => console.warn(error));

for (const radio of document.querySelectorAll('input[name="view"]')) {
  radio.addEventListener("change", () => {
    const flat = radio.value === "flat";
    root.classList.toggle("is-flat", flat);
    stage?.setFlat(flat);
  });
}

function show(says, words) {
  says.textContent = words;
  says.classList.add("is-said");
}

// A wheel that cannot be loaded leaves the picture, and says so.
async function wheel(canvas, says, options) {
  try {
    const { createWheel } = await import("./wheel.js");
    live.add(canvas);
    const made = await createWheel(canvas, {
      ...options,
      onChange(state) {
        // What the wheel announces is for screen readers; only the page's own answers are shown.
        if (state.announcement) {
          says.textContent = state.announcement;
          says.classList.remove("is-said");
        }
        options.onChange?.(state);
        stage?.touch(canvas);
      },
    });
    canvas.setAttribute("role", "application");
    canvas.tabIndex = 0;
    canvas.dataset.live = "true";
    // The wheel has fetched its face; file names and hashes may use it now.
    root.classList.add("has-mono");
    return made;
  } catch (error) {
    live.delete(canvas);
    picture(canvas);
    show(says, text("ui.noWheel"));
    console.warn(error);
    return null;
  }
}

const said = (item, fallback) => words.actions?.[item.id] ?? text(fallback, { label: item.label });

// The first wheel, ready at once.
let hero = null;
const heroFlip = () => {
  if (!hero) return;
  if (hero.state().open) hero.close();
  else hero.open(0);
};
wheel(canvases.hero, heroSays, {
  kind: "everyday",
  onChange(state) {
    toggle.setAttribute("aria-expanded", state.open);
    toggle.textContent = text(state.open ? "ui.closeWheelBtn" : "ui.openWheelBtn");
  },
  onPick: (item) => show(heroSays, said(item, "ui.picked")),
}).then((w) => {
  hero = w;
  if (!w) return;
  toggle.classList.remove("is-waiting");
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
  } else if (e.key === "Escape" && !e.defaultPrevented && hero?.state().open) hero.close();
});

// The second wheel takes files; the last one comes back beside the download button.
const pages = $("files-pages"), chips = [...document.querySelectorAll(".file-chip")];
const result = $("result-card"), resultName = $("result-name");
const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};
let files = null, filesFailed = false, held = "photo";
function filesChange(state) {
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
// A format picked gives the file's name with the new ending, as a card. Nothing is converted.
function filesPick(item) {
  show(filesSays, said(item, "ui.pickedFile"));
  if (!/^(?:[A-Z0-9]{2,5}|WEBM|WEBP)$/.test(item.label)) return;
  resultName.textContent = PRESETS[held][0].name.replace(/\.\w+$/, "." + item.label.toLowerCase());
  result.classList.remove("is-hidden");
}
function hand(preset) {
  // A press before the wheel is there is answered too.
  if (!files) {
    show(filesSays, text(filesFailed ? "ui.noWheel" : "ui.loading"));
    return;
  }
  held = preset;
  result.classList.add("is-hidden");
  files.setFiles(PRESETS[preset]);
  for (const c of chips) c.setAttribute("aria-pressed", c.dataset.preset === preset);
}
const ready = (node, start) => {
  const near = new IntersectionObserver((list) => {
    if (!list.some((e) => e.isIntersecting)) return;
    near.disconnect();
    start().catch((error) => console.warn(error));
  }, { rootMargin: "150% 0px" });
  near.observe(node);
};
ready($("convert"), async () => {
  files = await wheel(canvases.files, filesSays, { kind: "files", onChange: filesChange, onPick: filesPick });
  filesFailed = !files;
  if (files) hand("photo");
});
ready($("install"), async () => {
  const w = await wheel(canvases.final, finalSays, { kind: "everyday", onPick: (item) => show(finalSays, said(item, "ui.picked")) });
  if (w && !w.state().open) w.open(0);
});
$("files-reset").addEventListener("click", () => {
  files?.reset();
  result.classList.add("is-hidden");
  for (const c of chips) c.setAttribute("aria-pressed", "false");
});

// A card is chosen by a press, or dragged onto the wheel. The model draws the card in the hand;
// without it, a flat one follows the pointer and tilts with its speed.
const ghost = $("drag-ghost");
let drag = null, dragged = false;
for (const c of chips) {
  c.addEventListener("click", () => { if (!dragged) hand(c.dataset.preset); });
  c.addEventListener("pointerdown", (e) => {
    dragged = false;
    if (e.button === 0) drag = { card: c, x: e.clientX, y: e.clientY, last: e.clientX };
  });
}
const drop = (e) => {
  if (drag && dragged) stage?.hold(null, e.clientX, e.clientY);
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
    ghost.classList.toggle("is-hidden", Boolean(solid()));
  }
  if (solid()) return stage.hold(drag.card.dataset.preset, e.clientX, e.clientY);
  const tilt = still.matches ? 0 : Math.max(-14, Math.min(14, (e.clientX - drag.last) * 0.8));
  drag.last = e.clientX;
  ghost.style.transform = `translate(${e.clientX}px, ${e.clientY}px) translate(-50%, -50%) rotate(${tilt}deg)`;
});
addEventListener("pointerup", (e) => {
  if (drag && dragged && files) {
    const r = canvases.files.getBoundingClientRect();
    if (solid()) {
      // The place hit on the model, in the wheel's 520 units, is the place of the real wheel.
      const hit = stage.hitAt(e.clientX, e.clientY);
      if (hit) files.dropAt((hit.u * r.width) / 520, (hit.v * r.height) / 520);
    } else {
      const x = e.clientX - r.left, y = e.clientY - r.top;
      if (x >= 0 && y >= 0 && x <= r.width && y <= r.height) files.dropAt(x, y);
    }
  }
  drop(e);
});
addEventListener("pointercancel", drop);
