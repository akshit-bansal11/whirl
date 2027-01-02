// Page start: the words, the format filter and the three wheels. The 3D is scene.js, and the
// page is whole without it.
const $ = (id) => document.getElementById(id);
const words = JSON.parse($("whirl-i18n").textContent);
const text = (key, vars = {}) => {
  let s = key.split(".").reduce((o, k) => o?.[k], words) ?? "";
  for (const [k, v] of Object.entries(vars)) s = s.replaceAll("{" + k + "}", v);
  return s;
};
const still = matchMedia("(prefers-reduced-motion: reduce)");
const revealMs = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--reveal-ms"));

// The filter. Rows that stay move to their new places.
const filter = $("format-filter"), rows = [...document.querySelectorAll(".format-row")], count = $("format-count"), empty = $("format-empty");
function applyFilter() {
  const raw = filter.value.trim(), q = raw.toLowerCase();
  const was = new Map(rows.map((r) => [r, r.classList.contains("is-hidden") ? null : r.getBoundingClientRect().top]));
  let n = 0;
  for (const r of rows) {
    const hit = !q || r.textContent.toLowerCase().includes(q);
    r.classList.toggle("is-hidden", !hit);
    if (hit) n++;
  }
  count.textContent = text("ui.filterCount", { shown: n, total: rows.length });
  empty.textContent = !n && q ? text("ui.filterEmpty", { query: raw }) : "";
  empty.classList.toggle("is-hidden", !(!n && q));
  if (still.matches) return;
  for (const r of rows) {
    const from = was.get(r);
    if (from === null || r.classList.contains("is-hidden")) continue;
    const by = from - r.getBoundingClientRect().top;
    if (by) r.animate([{ transform: `translateY(${by}px)` }, {}], { duration: revealMs, easing: "cubic-bezier(0.23, 1, 0.32, 1)" });
  }
}
filter.addEventListener("input", applyFilter);
applyFilter();

const canvases = { hero: $("hero-wheel"), files: $("files-wheel"), final: $("final-wheel") };
const heroSays = $("hero-output"), filesSays = $("files-output"), finalSays = $("final-output"), toggle = $("hero-toggle");
toggle.classList.add("is-waiting");

// Until the wheel is there, its canvas shows the picture of it resting.
let scene = { touch() {} };
const poster = new Image();
const live = new Set();
function picture(c) {
  if (live.has(c) || !poster.naturalWidth) return;
  c.width = c.height = poster.naturalWidth;
  c.getContext("2d")?.drawImage(poster, 0, 0);
  scene.touch(c);
}
poster.addEventListener("load", () => Object.values(canvases).forEach(picture));
poster.src = document.querySelector(".poster").dataset.src;

// A third wheel, never shown: its first item's ring is the face of the 3D wheel's outer ring.
const ring = document.createElement("canvas");
async function openRing() {
  const { createWheel } = await import("./wheel.js");
  const made = await createWheel(ring, {
    kind: "everyday",
    onChange(state) {
      if (state.level < 1) return;
      ring.dataset.ready = "true";
      scene.touch(ring);
    },
  });
  // The first slot, straight up.
  made.point(260, 142);
}
openRing().catch((error) => console.warn(error));

// A script that fails to load or to start leaves an ordinary page.
import("./scene.js")
  .then(({ startScene, interactions }) => {
    interactions({ text });
    scene = startScene({
      canvas: $("scene"),
      sections: ["top", "wheel", "convert", "formats", "customize", "light", "install"].map($),
      slots: { ...canvases, edge: $("edge-slot") },
      ring,
      layers: [...document.querySelectorAll("[data-layer]")],
      cards: [...document.querySelectorAll(".fly-card")],
    });
  })
  .catch((error) => console.warn(error));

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
        scene.touch(canvas);
      },
    });
    canvas.setAttribute("role", "application");
    canvas.tabIndex = 0;
    canvas.dataset.live = "true";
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
const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};
let files = null, filesFailed = false;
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
function hand(preset) {
  // A press before the wheel is there is answered too.
  if (!files) {
    show(filesSays, text(filesFailed ? "ui.noWheel" : "ui.loading"));
    return;
  }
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
  files = await wheel(canvases.files, filesSays, { kind: "files", onChange: filesChange, onPick: (item) => show(filesSays, said(item, "ui.pickedFile")) });
  filesFailed = !files;
  if (files) hand("photo");
});
ready($("install"), async () => {
  const w = await wheel(canvases.final, finalSays, { kind: "everyday", onPick: (item) => show(finalSays, said(item, "ui.picked")) });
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
