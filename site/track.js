// The five steps of the first screen: a floor of wheels, and the one real wheel that stands up out
// of it, comes apart, takes a file and lies back. Only transform and opacity change, and nothing
// here draws a wheel.
const clamp = (v) => Math.min(1, Math.max(0, v));
const smooth = (w) => w * w * (3 - 2 * w);
const STEPS = 5;
const NAMES = ["everything", "more", "text", "code", "jpg", "pdf", "mp4", "png", "mix"];
const COLS = 6, ROWS = 5, TILE = 440, PITCH = 476;
// The real wheel's place in the field.
const SLOT = { c: 2, r: 1 };

// The floor's pictures are fetched after the page has been painted.
function lay(field) {
  const x = SLOT.c * PITCH + TILE / 2, y = SLOT.r * PITCH + TILE / 2;
  field.style.setProperty("--slot-x", `${x}px`);
  field.style.setProperty("--slot-y", `${y}px`);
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
      const img = new Image(TILE, TILE);
      img.className = "floor";
      img.alt = "";
      img.decoding = "async";
      img.src = `${field.dataset.src}${NAMES[(c + r * 4) % NAMES.length]}.png`;
      img.style.left = `${c * PITCH}px`;
      img.style.top = `${r * PITCH}px`;
      field.append(img);
    }
  }));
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
  lay(field);

  let wide, lying, side, floor, wheel, deckPose, gap;
  // The poses of the five steps, for this window.
  function measure() {
    const w = stick.clientWidth, h = stick.clientHeight;
    lying = h < 480;
    wide = w >= 820 || lying;
    side = 2 * Math.round((wide ? Math.min(0.74 * h, 0.46 * w) : Math.min(0.92 * w, 0.52 * h)) / 2);
    stick.style.setProperty("--side", `${side}px`);
    gap = lying ? 60 : 110;
    const u = wide ? Math.min(1.9, Math.max(1, w / 1440)) * (lying ? 0.55 : 1) : w / (3 * PITCH);
    const right = wide ? 0.24 * w : 0, low = wide ? 0.2 * h : 0.26 * h;
    const lies = { x: right, y: low, z: 0, rx: 58, rz: -32, s: u };
    const far = { x: right, y: 0.36 * h, z: -420, rx: 72, rz: -32, s: u };
    const up = { x: wide ? 0.06 * w : 0, y: wide ? 0.06 * h : 0.12 * h, z: 0, rx: 40, rz: -32, s: u };
    floor = [{ ...lies, o: 1 }, { ...far, o: 0.34 }, { ...far, o: 0.34 }, { ...far, o: 0.34 }, { ...up, o: 1 }];
    const inField = (p) => ({ x: p.x, y: p.y, z: p.z, rx: p.rx, rz: p.rz, s: (p.s * TILE) / side, oz: (24 * side) / TILE });
    const face = { x: Math.round(wide ? 0.23 * w : 0), y: Math.round(wide ? 0 : 0.18 * h), z: 0, rx: 0, rz: 0, s: 1, oz: 0 };
    // Room for the file plates under the wheel.
    const holds = { ...face, y: face.y - Math.round(wide ? 0.07 * h : 0.04 * h), s: wide ? 0.9 : 0.86 };
    deckPose = { x: wide ? 0.22 * w : 0, y: wide ? 0.1 * h : 0.22 * h, z: 0, rx: 58, rz: -32, s: wide ? 0.95 : 0.8, oz: 0 };
    wheel = [inField(lies), face, deckPose, holds, inField(up)];
  }

  let step = -1, rest = 0, queued = 0;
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
      onStep(now);
    }
    veil.style.opacity = hint.style.opacity = clamp(1 - t * 2);
    hint.style.visibility = t < 0.5 ? "" : "hidden";
    clearTimeout(rest);
    rest = setTimeout(() => onRest(step), 150);
  }
  const soon = () => (queued ||= requestAnimationFrame(frame));
  addEventListener("scroll", soon, { passive: true });
  new ResizeObserver(() => { measure(); soon(); }).observe(stick);
  measure();
  frame();
}
