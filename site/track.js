// The five steps of the first screen: a floor of wheels, and the one real wheel that stands up out
// of it, comes apart, takes a file and lies back. Only transform and opacity change, and nothing
// here draws a wheel.
const clamp = (v) => Math.min(1, Math.max(0, v));
const smooth = (w) => w * w * (3 - 2 * w);
const STEPS = 5;
const NAMES = ["everything", "more", "text", "code", "jpg", "pdf", "mp4", "png", "mix"];
// Tiles are cut to the disc (348 px of the 520 px picture) and packed like a honeycomb.
const COLS = 8, ROWS = 8, BOX = 520, TILE = 348, PITCH = 376, ROW = 0.866 * PITCH;
// The real wheel's place in the field.
const SLOT = { c: 3, r: 4 };

// The floor's pictures are fetched after the page has been painted.
function lay(field) {
  // Odd rows are moved by half a pitch.
  const left = (c, r) => c * PITCH + (r % 2) * (PITCH / 2);
  const x = left(SLOT.c, SLOT.r) + TILE / 2, y = SLOT.r * ROW + TILE / 2;
  field.style.transformOrigin = `${x}px ${y}px`;
  field.style.left = `${-x}px`;
  field.style.top = `${-y}px`;
  const place = document.createElement("div");
  place.className = "place";
  place.style.left = `${x}px`;
  place.style.top = `${y}px`;
  field.append(place);
  requestAnimationFrame(() => requestAnimationFrame(() => {
    for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLS; c++) {
      if (r === SLOT.r && c === SLOT.c) continue;
      const img = new Image(BOX, BOX);
      img.className = "floor";
      img.alt = "";
      img.decoding = "async";
      img.src = `${field.dataset.src}${NAMES[(c + r * 4) % NAMES.length]}.png`;
      img.style.left = `${left(c, r)}px`;
      img.style.top = `${r * ROW}px`;
      field.append(img);
    }
  }));
  return place;
}

const put = (el, p) => {
  const turn = p.rx || p.rz ? ` rotateX(${p.rx.toFixed(2)}deg) rotateZ(${p.rz.toFixed(2)}deg)` : "";
  const grow = p.s === 1 ? "" : ` scale3d(${p.s.toFixed(4)},${p.s.toFixed(4)},${p.s.toFixed(4)})`;
  const lift = p.oz ? ` translateZ(${p.oz.toFixed(1)}px)` : "";
  el.style.transform = `translate3d(${p.x.toFixed(1)}px,${p.y.toFixed(1)}px,${p.z.toFixed(1)}px)${turn}${grow}${lift}`;
};
const mix = (a, b, t) => Object.fromEntries(Object.keys(a).map((k) => [k, t === 0 ? a[k] : t === 1 ? b[k] : a[k] + (b[k] - a[k]) * t]));

export function startTrack({ onStep, onRest }) {
  const track = document.querySelector(".track"), stick = track.querySelector(".stick");
  const field = document.getElementById("field"), sheet = document.getElementById("sheet"), deck = document.getElementById("deck");
  const caps = [...stick.querySelectorAll(".cap")], parts = [...stick.querySelectorAll(".part-list li")];
  const layers = [...deck.children], veil = stick.querySelector(".veil"), hint = stick.querySelector(".scroll-hint");
  const place = lay(field);

  let wide, side, floor, wheel, gap;
  // The poses of the five steps, for this window.
  function measure() {
    const w = stick.clientWidth, h = stick.clientHeight;
    wide = w >= 820 || h < 480;
    // The box the wheel is drawn in; its disc is two thirds of it.
    side = 2 * Math.round((wide ? Math.min(0.94 * h, 0.58 * w) : Math.min(1.28 * w, 0.68 * h)) / 2);
    stick.style.setProperty("--side", `${side}px`);
    gap = 0.2 * side;
    // A wheel of the floor: its box is .46 of the window, on a phone its disc 300 px.
    const u = wide ? (0.46 * w) / BOX : 300 / TILE;
    // On a phone the first step lies lower, under the words.
    const lies = { x: wide ? Math.round(0.23 * w) : 0, y: (wide ? 0.12 : 0.29) * h, z: 0, rx: 52, rz: -24, s: u };
    const far = { ...lies, y: (wide ? 0.12 : 0.22) * h, z: -300, rx: 62 };
    const up = { ...lies, x: 0, y: 0.22 * h, s: wide ? u * 1.1 : u };
    floor = [{ ...lies, o: 1 }, { ...far, o: 0.29 }, { ...far, o: 0.29 }, { ...far, o: 0.29 }, { ...up, o: 1 }];
    // The wheel in its place in the field, lifted 24 px off it.
    const inField = (p) => ({ x: p.x, y: p.y, z: p.z, rx: p.rx, rz: p.rz, s: (p.s * BOX) / side, oz: (24 * side) / BOX });
    const face = { x: wide ? Math.round(0.23 * w) : 0, y: Math.round(wide ? 0.02 * h : 0.2 * h), z: 0, rx: 0, rz: 0, s: 1, oz: 0 };
    // Room for the file plates under the wheel.
    const holds = { ...face, y: Math.round(wide ? -0.05 * h : 0.1 * h), s: 0.8 };
    // The middle of the three sheets' stack lies .17 of the side above the lowest one.
    // The outer sheet (257 of 520 units) stays a gutter inside the window, as the perspective widens it.
    const x = wide ? 0.2 * w : 0;
    const room = 0.5 * w - Math.min(64, Math.max(16, 0.032 * w));
    const fits = (room - x) / (Math.hypot(1, (0.848 * room) / 1400) * 0.4943 * side);
    const s = Math.min(wide ? 0.9 : 0.66, fits);
    const apart = { x, y: (wide ? 0.03 : 0.2) * h + 0.17 * side * s, z: 0, rx: 58, rz: -32, s, oz: 0 };
    wheel = [inField(lies), face, apart, holds, inField(up)];
  }

  let step = -1, rest = 0, queued = 0;
  // On a phone the veil ends where the words of the step end, above the wheel.
  function words() {
    const cap = caps[step];
    if (!cap) return;
    const end = (cap.querySelector(".cap-text") ?? cap).getBoundingClientRect().bottom - stick.getBoundingClientRect().top;
    stick.style.setProperty("--words", `${end}px`);
  }
  function frame() {
    queued = 0;
    const box = track.getBoundingClientRect();
    const u = clamp(-box.top / Math.max(1, box.height - stick.clientHeight)) * (STEPS - 1);
    const i = Math.min(STEPS - 2, Math.floor(u));
    // Each step holds still for half of its length.
    const k = smooth(clamp((u - i - 0.25) / 0.5)), t = i + k;
    const f = mix(floor[i], floor[i + 1], k);
    put(field, f);
    field.style.opacity = f.o;
    const pose = mix(wheel[i], wheel[i + 1], k);
    // The wheel turns by 30 degrees while it is apart.
    const turn = 30 * clamp((u - 1.75) / 0.5);
    const apart = t > 1.6 && t < 2.4;
    const open = smooth(clamp((0.4 - Math.abs(t - 2)) / 0.3));
    if (apart) pose.rz += (turn - 15) * open;
    put(sheet, pose);
    sheet.style.visibility = apart ? "hidden" : "";
    deck.style.visibility = apart ? "visible" : "hidden";
    if (apart) {
      put(deck, pose);
      layers.forEach((layer, n) => (layer.style.transform = `translateZ(${(n * gap * open).toFixed(1)}px)`));
    }
    // The row whose turn it is, while the three sheets hold.
    const part = Math.min(2, Math.floor(clamp((u - 1.6) / 0.8) * 3));
    parts.forEach((li, n) => li.classList.toggle("is-current", n === part));
    const now = Math.round(t);
    if (now !== step) {
      step = now;
      caps.forEach((cap) => cap.classList.toggle("is-on", cap.classList.contains(`cap-${now + 1}`)));
      words();
      onStep(now);
    }
    hint.style.opacity = clamp(1 - t * 2);
    hint.style.visibility = t < 0.5 ? "" : "hidden";
    // The veil over the words goes as the floor comes up to fill the window.
    veil.style.opacity = wide ? clamp((3.75 - t) * 2) : 1;
    // The dashed place shows only while the wheel is lifted off it.
    place.style.opacity = t < 0.5 || t > 3.5 ? 1 : 0;
    clearTimeout(rest);
    rest = setTimeout(() => onRest(step), 150);
  }
  const soon = () => (queued ||= requestAnimationFrame(frame));
  addEventListener("scroll", soon, { passive: true });
  const sizes = new ResizeObserver(() => { measure(); words(); soon(); });
  sizes.observe(stick);
  sizes.observe(caps[0]);
  measure();
  frame();
}
