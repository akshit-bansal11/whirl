// The 3D wheel, the poses the scroll gives it, and the small interactions.
// The maths at the top is pure and runs in Node, where check.mjs tries it.
const BOX = 520, HUB = 64.25, SPLIT = 175, OUT = 257, LOW = 237.2, THICK = 26, BEVEL = 3;
const TAN = Math.tan((14 * Math.PI) / 180); // half of a 28 degree camera
const clamp = (v) => Math.min(1, Math.max(0, v));
const mix = (a, b, w) => a + (b - a) * w;
const smooth = (w) => w * w * (3 - 2 * w);

// at (section number + progress through it), slot, tilt, turn, scale, lift of the four layers, opacity
const FLAT = [0, 0, 0, 0];
const TABLE = [
  [0, "hero", 0, 0, 1, FLAT, 1],
  [0.12, "hero", 0, 0, 1, FLAT, 1],
  [0.85, "stage", 46, 30, 1, FLAT, 1],
  [1, "stage", 46, 30, 1, FLAT, 1],
  [1.2, "stage", 46, 30, 0.95, [0, 40, 40, 40], 1],
  [1.4, "stage", 46, 30, 0.9, [0, 40, 70, 70], 1],
  [1.6, "stage", 46, 30, 0.88, [0, 40, 70, 100], 1],
  [1.75, "stage", 46, 30, 0.88, [0, 40, 70, 100], 1],
  [1.9, "stage", 30, 12, 0.96, FLAT, 1],
  [2, "files", 0, 0, 1, FLAT, 1],
  [4.4, "edge", 80, 0, 1, FLAT, 0],
  [4.9, "edge", 80, 10, 1, FLAT, 1],
  [5.5, "edge", 80, 80, 1, FLAT, 1],
  [5.97, "final", 0, 0, 1, FLAT, 1],
  [7, "final", 0, 0, 1, FLAT, 1],
];

// The same scroll position always gives the same pose. Phones lift the layers less.
export function pose(t, narrow = false) {
  const at = Math.min(TABLE.at(-1)[0], Math.max(0, t));
  const i = Math.max(1, TABLE.findIndex((k) => k[0] >= at));
  const a = TABLE[i - 1], b = TABLE[i], w = smooth(clamp((at - a[0]) / (b[0] - a[0])));
  const gap = narrow ? 0.65 : 1;
  return {
    from: a[1], to: b[1], w,
    rx: mix(a[2], b[2], w), rz: mix(a[3], b[3], w), s: mix(a[4], b[4], w),
    lift: a[5].map((v, j) => mix(v, b[5][j], w) * gap),
    a: mix(a[6], b[6], w),
  };
}

// 0 while the wheel is the flat picture, 1 once it is clearly a thing in space.
export const solidity = (p) => clamp((Math.abs(p.rx) + Math.abs(p.rz)) / 24 + p.lift[3] / 40);

// Outside these ranges the flat canvas in the page is what is shown.
export const flying = (t) => (t > 0.12 && t < 2) || (t > 4.4 && t < 5.97);

// Section number plus the progress to the next one. tops are document offsets, in order.
export function sceneAt(scroll, tops) {
  let i = 0;
  while (i + 1 < tops.length && scroll >= tops[i + 1]) i++;
  return i + 1 < tops.length ? i + clamp((scroll - tops[i]) / (tops[i + 1] - tops[i])) : i;
}

// A point of the wheel (units from its centre, y down, z to the viewer) on the screen.
// rect = { x, y (centre), size (side of the 520 unit box) }, h = height of the view. The vertex shader does the same.
export function project([x, y, z], p, rect, h) {
  const u = (rect.size / BOX) * p.s, cz = Math.cos((p.rz * Math.PI) / 180), sz = Math.sin((p.rz * Math.PI) / 180);
  const cx = Math.cos((p.rx * Math.PI) / 180), sx = Math.sin((p.rx * Math.PI) / 180);
  const b = x * sz + y * cz, d = h / 2 / TAN, f = d / (d - (b * sx + z * cx) * u);
  return [rect.x + (x * cz - y * sz) * u * f, rect.y + (b * cx - z * sx) * u * f];
}

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

// Nine numbers a vertex: position, normal, colour. Four layers (hub, 10, 10, 5) and the shadow.
export function mesh(hues, disc, hubColour) {
  const top = rgb(disc);
  const out = [];
  const v = (r, a, z, nr, nz, col, na = a) => out.push(r * Math.cos(a), r * Math.sin(a), z, nr * Math.cos(na), nr * Math.sin(na), nz, ...col);
  const quad = (p, q, r, s) => { v(...p); v(...q); v(...r); v(...p); v(...r); v(...s); };
  // A ring strip from (r0, z0) to (r1, z1) between two angles, with one normal (radial part, z part).
  const strip = (r0, z0, r1, z1, a0, a1, nr, nz, col) => quad([r0, a0, z0, nr, nz, col], [r1, a0, z1, nr, nz, col], [r1, a1, z1, nr, nz, col], [r0, a1, z0, nr, nz, col]);
  const slab = (r0, r1, a0, a1, hue, lid) => {
    const side = hue.map((c) => c * 0.5), in0 = r0 ? r0 + BEVEL : 0, k = Math.SQRT1_2;
    for (let j = 0; j < 6; j++) {
      const s = a0 + ((a1 - a0) * j) / 6, e = a0 + ((a1 - a0) * (j + 1)) / 6;
      strip(in0, 0, r1 - BEVEL, 0, s, e, 0, 1, lid);
      strip(r1 - BEVEL, 0, r1, -BEVEL, s, e, k, k, hue);
      strip(r1, -BEVEL, r1, -THICK, s, e, 1, 0, side);
      if (r0) {
        strip(r0, -BEVEL, in0, 0, s, e, -k, k, hue);
        strip(r0, -THICK, r0, -BEVEL, s, e, -1, 0, side);
      }
    }
    // The two flat ends, seen only where a layer has gaps.
    for (const [a, turn] of [[a0, -1], [a1, 1]]) {
      const n = a + (turn * Math.PI) / 2, cap = (r, z) => [r, a, z, 1, 0, side, n];
      // They follow the bevels: a square corner would stick out of the top as a small tooth.
      quad(cap(r0, -THICK), cap(r1, -THICK), cap(r1, -BEVEL), cap(r0, -BEVEL));
      quad(cap(r0, -BEVEL), cap(r1, -BEVEL), cap(r1 - BEVEL, 0), cap(in0, 0));
    }
  };
  const layers = [[0, HUB, 10, 36, 0], [HUB, SPLIT, 10, 36, 0], [SPLIT, OUT, 10, 36, 0], [SPLIT, LOW, 5, 36, 3]].map(([r0, r1, n, width, gap], layer) => {
    const first = out.length / 9;
    for (let i = 0; i < n; i++) {
      // The first place is at the top, as in the app.
      const mid = ((-90 + i * width - (layer === 3 ? 72 : 0)) * Math.PI) / 180, half = ((width - gap) * Math.PI) / 360;
      slab(r0, r1, mid - half, mid + half, rgb(layer ? hues[i] : hubColour), top);
    }
    return [first, out.length / 9 - first];
  });
  const first = out.length / 9, black = [0, 0, 0], q = 330;
  const c = (x, y) => [Math.hypot(x, y), Math.atan2(y, x), 0, 0, 1, black];
  quad(c(-q, -q), c(q, -q), c(q, q), c(-q, q));
  return { data: new Float32Array(out), layers, shadow: [first, 6] };
}

// A file card on its way from the depth onto the wheel: offsets in px from the wheel's centre.
export function cardPose(i, t) {
  const k = smooth(clamp((t - 1.66 - i * 0.03) / 0.2)), far = 1 - k;
  return {
    x: (i - 1) * mix(280, 62, k), y: mix(-260, (i - 1) * 18, k) - Math.sin(Math.PI * k) * 150,
    z: -900 * far, rx: -55 * far, rz: (i - 1) * 14 * (1 + far),
    // Gone before the section rests: nothing covers the wheel there.
    a: Math.min(1, k * 3) * (1 - clamp((t - 1.9) / 0.08)),
  };
}

const VERT = `#version 300 es
in vec3 pos; in vec3 normal; in vec3 colour;
uniform vec4 turn; uniform vec4 rect; uniform vec2 view; uniform float lift;
out vec3 n; out vec3 col; out vec2 uv; out float face; out vec2 flatPos;
vec3 rot(vec3 p) {
  vec2 a = vec2(p.x * turn.x - p.y * turn.y, p.x * turn.y + p.y * turn.x);
  return vec3(a.x, a.y * turn.z - p.z * turn.w, a.y * turn.w + p.z * turn.z);
}
void main() {
  vec3 q = rot(pos + vec3(0.0, 0.0, lift)) * rect.z;
  float w = rect.w - q.z;
  // Depth runs from half the camera distance to one and a half. It has to go with 1 / w, or it is
  // interpolated wrongly across a face.
  gl_Position = vec4(2.0 * (rect.x * w + q.x * rect.w) / view.x - w, w - 2.0 * (rect.y * w + q.y * rect.w) / view.y, 2.0 * w - 1.5 * rect.w, w);
  n = rot(normal); col = colour; face = step(0.5, normal.z); flatPos = pos.xy; uv = pos.xy / 520.0 + 0.5;
}`;
const FRAG = `#version 300 es
precision mediump float;
in vec3 n; in vec3 col; in vec2 uv; in float face; in vec2 flatPos;
uniform sampler2D tex; uniform float lit; uniform float textured; uniform float shadow; uniform float fade; uniform float ring;
out vec4 o;
void main() {
  if (shadow > 0.5) { o = vec4(0.0, 0.0, 0.0, 0.6 * lit * fade * (1.0 - smoothstep(0.35, 1.0, length(flatPos) / 300.0))); return; }
  // The outer ring is only where its picture has items: an arc, not the whole circle.
  if (ring > 0.5 && texture(tex, normalize(flatPos) * (215.0 / 520.0) + 0.5).a < 0.5) discard;
  vec4 c = vec4(col, 1.0) * lit;
  if (face > 0.5) { vec4 t = texture(tex, uv) * textured; c = t + c * (1.0 - t.a); }
  vec3 m = normalize(n);
  float key = 0.45 + 0.7 * max(dot(m, normalize(vec3(-0.4, -0.6, 0.7))), 0.0);
  float rim = pow(max(dot(m, normalize(vec3(0.8, 0.1, -0.2))), 0.0), 2.0) * 0.35;
  c.rgb = c.rgb * mix(1.0, key, lit) + rim * lit * c.a;
  o = c * fade;
  if (o.a < 0.01) discard;
}`;

function renderer(canvas) {
  const gl = canvas.getContext("webgl2", { antialias: true });
  if (!gl) return null;
  const program = gl.createProgram();
  for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  // The colours are the style sheet's own.
  const css = getComputedStyle(document.documentElement), token = (name) => css.getPropertyValue(name).trim();
  const m = mesh(Array.from({ length: 10 }, (_, i) => token(`--h${i}`)), token("--disc"), token("--control"));
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, m.data, gl.STATIC_DRAW);
  ["pos", "normal", "colour"].forEach((name, i) => {
    const at = gl.getAttribLocation(program, name);
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 36, i * 12);
  });
  const u = Object.fromEntries(["turn", "rect", "view", "lift", "lit", "textured", "shadow", "fade", "ring"].map((k) => [k, gl.getUniformLocation(program, k)]));
  // One picture for the wheel, one for its outer ring.
  const textures = [0, 1].map(() => {
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    return texture;
  });
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  const uploaded = [null, null];
  const upload = (i, source) => {
    gl.bindTexture(gl.TEXTURE_2D, textures[i]);
    if (uploaded[i] === source || !source.width) return;
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    uploaded[i] = source;
  };
  return {
    stale(source) { uploaded[uploaded[1] === source ? 1 : 0] = null; },
    clear() { gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); },
    draw(p, rect, source, ring) {
      const dpr = Math.min(devicePixelRatio, 2), w = canvas.clientWidth, h = canvas.clientHeight;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      this.clear();
      const rz = (p.rz * Math.PI) / 180, rx = (p.rx * Math.PI) / 180, lit = solidity(p);
      gl.uniform4f(u.turn, Math.cos(rz), Math.sin(rz), Math.cos(rx), Math.sin(rx));
      gl.uniform4f(u.rect, rect.x, rect.y, (rect.size / BOX) * p.s, h / 2 / TAN);
      gl.uniform2f(u.view, w, h);
      gl.uniform1f(u.lit, lit);
      gl.uniform1f(u.fade, p.a);
      gl.depthMask(false);
      gl.uniform1f(u.shadow, 1);
      gl.uniform1f(u.lift, -70);
      gl.uniform1f(u.ring, 0);
      gl.drawArrays(gl.TRIANGLES, ...m.shadow);
      gl.depthMask(true);
      gl.uniform1f(u.shadow, 0);
      // The third level is not drawn: the wheel of this page has no items there, and empty slabs
      // would cover those of the ring.
      m.layers.slice(0, 3).forEach((range, i) => {
        // The two outer rings are not part of the resting wheel: each shows as it lifts off
        // the one below, so the tilted wheel is the flat one.
        const shown = i < 2 ? 1 : clamp((p.lift[i] - p.lift[i - 1]) / 30);
        if (!shown) return;
        gl.uniform1f(u.fade, p.a * shown);
        gl.uniform1f(u.lift, p.lift[i]);
        gl.uniform1f(u.textured, 1);
        const ringed = i === 2 && ring.dataset.ready === "true";
        upload(ringed ? 1 : 0, ringed ? ring : source);
        gl.uniform1f(u.ring, ringed ? 1 : 0);
        // A layer still coming in is see-through. Its depth is laid down first, or the walls behind
        // its top would be mixed into it as teeth.
        gl.colorMask(false, false, false, false);
        gl.drawArrays(gl.TRIANGLES, ...range);
        gl.colorMask(true, true, true, true);
        gl.drawArrays(gl.TRIANGLES, ...range);
      });
    },
  };
}

// o: { canvas, sections (7, in order), slots: { hero, files, edge, final }, layers, cards }.
// Returns { touch(canvas) }: a flat wheel has redrawn. Nothing runs unless something changed.
export function startScene(o) {
  const root = document.documentElement, still = matchMedia("(prefers-reduced-motion: reduce)");
  let gl = still.matches || navigator.connection?.saveData ? null : renderer(o.canvas);
  if (!gl) return { touch() {} };
  root.classList.add("has-3d");
  let queued = false, frames = 0;
  const flat = [[o.slots.hero, (t) => t > 0.12], [o.slots.files, (t) => t < 2], [o.slots.final, (t) => t < 5.97]];

  function draw() {
    queued = false;
    if (!gl) return;
    const w = o.canvas.clientWidth, h = o.canvas.clientHeight, narrow = w < 900;
    const tops = o.sections.map((s, i) => (i ? s.getBoundingClientRect().top + scrollY : 0));
    const t = sceneAt(scrollY, tops), p = pose(t, narrow);
    const rect = (name) => {
      if (name === "stage") return narrow ? { x: w * 0.5, y: h * 0.28, size: Math.min(w * 0.84, h * 0.44) } : { x: w * 0.72, y: h * 0.52, size: Math.min(w * 0.44, h * 0.74) };
      const r = o.slots[name].getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height / 2, size: r.width };
    };
    for (const [slot, away] of flat) slot.classList.toggle("is-flying", away(t));
    const show = flying(t) && p.a > 0;
    o.canvas.classList.toggle("is-on", show);
    o.canvas.classList.toggle("is-stage", narrow && t > 0.7 && t < 2);
    o.canvas.classList.toggle("is-behind", t > 4.4 && t < 5.6);
    if (show) {
      const a = rect(p.from), b = rect(p.to);
      const source = t < 1.8 ? o.slots.hero : t < 3 ? o.slots.files : o.slots.final;
      gl.draw(p, { x: mix(a.x, b.x, p.w), y: mix(a.y, b.y, p.w), size: mix(a.size, b.size, p.w) }, source, o.ring);
      o.canvas.dataset.frames = ++frames;
    }
    // The third level is not drawn, so its line is never lit.
    o.layers.forEach((line, i) => line.classList.toggle("is-on", t >= 0.9 && t < 2 && i < 3 && (i === 0 || p.lift[i] > 25)));
    const target = rect("files");
    o.cards.forEach((card, i) => {
      const c = cardPose(i, t);
      // A phone has no room for them beside the words.
      const a = narrow ? 0 : c.a;
      card.style.opacity = a;
      card.style.transform = a ? `translate(${target.x + c.x}px, ${target.y + c.y}px) translate(-50%, -50%) perspective(900px) translateZ(${c.z}px) rotateX(${c.rx}deg) rotate(${c.rz}deg)` : "";
    });
  }
  // A failure half way must not leave a wheel hidden.
  const frame = () => {
    try {
      draw();
    } catch (error) {
      off();
      console.warn(error);
    }
  };
  const schedule = () => { if (!queued) { queued = true; requestAnimationFrame(frame); } };
  const off = () => {
    gl = null;
    root.classList.remove("has-3d");
    o.canvas.classList.remove("is-on", "is-stage");
    for (const [slot] of flat) slot.classList.remove("is-flying");
  };
  addEventListener("scroll", schedule, { passive: true });
  addEventListener("resize", schedule);
  new ResizeObserver(schedule).observe(document.body);
  still.addEventListener("change", () => { if (still.matches) off(); });
  o.canvas.addEventListener("webglcontextlost", off);
  // A wheel reached by the keyboard is brought to where it is flat.
  for (const [slot] of flat) slot.addEventListener("focus", () => { if (slot.classList.contains("is-flying")) slot.closest("section").scrollIntoView(); });
  schedule();
  return { touch(source) { gl?.stale(source); schedule(); } };
}

// Each number in the text runs up from zero, with as many decimals as it ends with.
function countUp(el, duration) {
  const whole = el.textContent, from = performance.now();
  const step = (now) => {
    const k = smooth(clamp((now - from) / duration));
    el.textContent = whole.replace(/\d+(\.\d+)?/g, (n, dot) => (n * k).toFixed(dot ? dot.length - 1 : 0));
    if (k < 1) requestAnimationFrame(step);
    else el.textContent = whole;
  };
  requestAnimationFrame(step);
}

// The small interactions: none of them is needed to use the page.
export function interactions({ text }) {
  const still = matchMedia("(prefers-reduced-motion: reduce)");

  // The menu marks the section being read.
  const links = [...document.querySelectorAll('.nav-link[href^="#"]')];
  const seen = new IntersectionObserver((list) => {
    for (const e of list) if (e.isIntersecting) for (const a of links) {
      if (a.hash === "#" + e.target.id) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
  }, { rootMargin: "-45% 0px -54% 0px" });
  for (const s of document.querySelectorAll("main section[id]")) seen.observe(s);

  // The checksum gets a copy button; it says "Copied" only once the clipboard has it.
  for (const code of document.querySelectorAll(".release-sha code")) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn btn-copy";
    b.textContent = text("ui.copyChecksum");
    b.addEventListener("click", async () => {
      // The button keeps its width while its words change.
      b.style.minWidth = `${b.offsetWidth}px`;
      let done = true;
      try { await navigator.clipboard.writeText(code.textContent); } catch { done = false; }
      b.textContent = text(done ? "ui.copied" : "ui.copyFailed");
      if (done) b.dataset.state = "done";
      setTimeout(() => { b.textContent = text("ui.copyChecksum"); delete b.dataset.state; }, done ? 2000 : 6000);
    });
    code.after(b);
  }

  // What lies further down comes in as it is reached, and its numbers count up once. Without
  // scripts or with reduced motion, all of it simply stands there.
  if (!still.matches) {
    const token = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    const duration = parseFloat(token("--reveal-ms")), easing = token("--ease");
    const waiting = new Map();
    const reach = new IntersectionObserver((list) => {
      for (const e of list) {
        if (!e.isIntersecting) continue;
        reach.unobserve(e.target);
        waiting.get(e.target).play();
        const number = e.target.querySelector(".metric-val");
        if (number) countUp(number, duration);
      }
    });
    const parts = ".section-head, .filter-bar, .format-row, .feature-item, .metric-cell, .privacy-item, .install-step, .faq-item:not(.more)";
    for (const el of document.querySelectorAll(parts)) {
      if (el.getBoundingClientRect().top < innerHeight) continue;
      const delay = ([...el.parentElement.children].indexOf(el) % 4) * 40;
      const come = el.animate([{ opacity: 0, transform: "translateY(24px)" }, { opacity: 1, transform: "none" }], { duration, delay, easing, fill: "backwards" });
      come.pause();
      waiting.set(el, come);
      reach.observe(el);
    }
  }

  // The download button answers the press.
  for (const a of document.querySelectorAll('a.btn-primary[href*="/releases/download/"]')) {
    const label = a.textContent;
    a.addEventListener("click", () => {
      a.style.minWidth = `${a.offsetWidth}px`;
      a.textContent = text("ui.downloading");
      a.dataset.state = "done";
      setTimeout(() => { a.textContent = label; delete a.dataset.state; }, 2500);
    });
  }
  // File cards lean towards the pointer.
  for (const card of document.querySelectorAll(".file-chip")) {
    card.addEventListener("pointermove", (e) => {
      if (still.matches || e.pointerType !== "mouse") return;
      const r = card.getBoundingClientRect(), x = (e.clientX - r.left) / r.width - 0.5, y = (e.clientY - r.top) / r.height - 0.5;
      card.style.transform = `perspective(600px) translateY(-3px) rotateX(${-y * 12}deg) rotateY(${x * 12}deg)`;
    });
    card.addEventListener("pointerleave", () => (card.style.transform = ""));
  }

  // The settings picture lies flat in the depth and rises upright as it comes near.
  const frame = document.querySelector(".settings-frame");
  let queued = false;
  const rise = () => {
    queued = false;
    const far = !document.documentElement.classList.contains("has-3d") || still.matches ? 0 : 1 - smooth(clamp((innerHeight - frame.parentElement.getBoundingClientRect().top) / (innerHeight * 0.75)));
    frame.style.transform = far ? `perspective(1400px) translateZ(${-260 * far}px) rotateX(${58 * far}deg)` : "";
  };
  addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(rise); } }, { passive: true });
  rise();
}
