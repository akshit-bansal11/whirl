// The stage of the website: one fixed WebGL2 canvas behind the page with the lit room and the
// wheel as a machined object. The real wheel (wheel.js) decides everything about its menu: this
// file draws its pieces and its picture, and hands it what the hand does to the model.
// The maths at the top is pure and runs in Node, where check.mjs tries it.
const HUB = 64.25, DEPTH = 16, BEVEL = 4, GAP = 5, RIM = 274, HALF = 260;
const TAN = Math.tan((14 * Math.PI) / 180); // half of a 28 degree camera
const RAD = Math.PI / 180;
// The brightest the ground gets: base + light * GLOW + GROOVE. check.mjs holds the text against it.
export const GLOW = 0.2, GROOVE = 0.05, BASE = [6 / 255, 6 / 255, 7 / 255];

const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const mix = (a, b, w) => a + (b - a) * w;
const smooth = (w) => w * w * (3 - 2 * w);

// Section number plus the progress to the next one. tops are document offsets, in order.
export function progress(scroll, tops) {
  let i = 0;
  while (i + 1 < tops.length && scroll >= tops[i + 1]) i++;
  return i + 1 < tops.length ? i + clamp((scroll - tops[i]) / (tops[i + 1] - tops[i])) : i;
}

// Row-major, model to view: x right, y down, z to the viewer. Degrees.
export function rotation(tilt, yaw, turn) {
  const cx = Math.cos(tilt * RAD), sx = Math.sin(tilt * RAD), cy = Math.cos(yaw * RAD), sy = Math.sin(yaw * RAD);
  const cz = Math.cos(turn * RAD), sz = Math.sin(turn * RAD);
  // Rx(tilt) * Ry(yaw) * Rz(turn)
  return [
    cy * cz, -cy * sz, sy,
    sx * sy * cz + cx * sz, cx * cz - sx * sy * sz, -sx * cy,
    sx * sz - cx * sy * cz, cx * sy * sz + sx * cz, cx * cy,
  ];
}

// view = { x, y: the wheel's centre on screen, k: px per unit, d: camera distance, m: rotation }.
// The vertex shader does the same.
export function project([px, py, pz], { x, y, k, d, m }) {
  const qx = (m[0] * px + m[1] * py + m[2] * pz) * k, qy = (m[3] * px + m[4] * py + m[5] * pz) * k;
  const f = d / (d - (m[6] * px + m[7] * py + m[8] * pz) * k);
  return [x + qx * f, y + qy * f];
}

// The ray from the camera through a screen point, in the model's own units.
export function ray(sx, sy, { x, y, k, d, m }) {
  const back = (a, b, c) => [(m[0] * a + m[3] * b + m[6] * c) / k, (m[1] * a + m[4] * b + m[7] * c) / k, (m[2] * a + m[5] * b + m[8] * c) / k];
  return { o: back(0, 0, d), v: back(sx - x, sy - y, -d) };
}

// The nearest piece whose top the ray meets. A piece: { layer, place, r0, r1, a0, a1, z }, angles
// in the app's degrees: 0 up, clockwise. u and v are in the wheel's 520 box.
export function cast({ o, v }, pieces) {
  let best = null, near = Infinity;
  for (const p of pieces) {
    const t = (p.z - o[2]) / v[2];
    if (!(t > 0 && t < near)) continue;
    const x = o[0] + v[0] * t, y = o[1] + v[1] * t, r = Math.hypot(x, y);
    if (r < p.r0 || r > p.r1) continue;
    const a = Math.atan2(x, -y) / RAD;
    if (p.a1 - p.a0 < 360 && (((a - p.a0) % 360) + 360) % 360 > p.a1 - p.a0) continue;
    near = t;
    best = { layer: p.layer, place: p.place, u: x + HALF, v: y + HALF };
  }
  return best;
}

// One fixed step of a critically damped spring: it arrives without swinging past.
export function spring(s, target, stiffness, dt) {
  s.v += (stiffness * (target - s.x) - 2 * Math.sqrt(stiffness) * s.v) * dt;
  s.x += s.v * dt;
  if (Math.abs(target - s.x) < 0.01 && Math.abs(s.v) < 0.05) {
    s.x = target;
    s.v = 0;
    return false;
  }
  return true;
}

// Colours are mixed in OKLab, so that a change of hue does not pass through mud.
const linear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const encoded = (c) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
function lab([r, g, b]) {
  [r, g, b] = [r, g, b].map(linear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
}
const unlab = ([L, A, B]) => {
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3, m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3, s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s]
    .map((c) => clamp(encoded(Math.max(0, c))));
};
export function mixColour(a, b, w) {
  const from = lab(a), to = lab(b);
  return unlab(from.map((v, i) => mix(v, to[i], w)));
}
// What a light turns into where it runs out. A darkened yellow reads as olive, so yellows go to
// an orange brown there; every colour keeps a little more of its strength.
export function deepen(colour) {
  const [L, A, B] = lab(colour), hue = Math.atan2(B, A) / RAD, h = (hue > 65 && hue < 115 ? 58 : hue) * RAD, chroma = Math.hypot(A, B) * 1.15;
  return unlab([L * (hue > 65 && hue < 115 ? 0.88 : 1), chroma * Math.cos(h), chroma * Math.sin(h)]);
}

// Six numbers a vertex: position, normal.
const vertex = (out, r, a, z, nr, na, nz) => {
  const s = Math.sin(a * RAD), c = Math.cos(a * RAD), n = Math.hypot(nr, na, nz) || 1;
  out.push(r * s, -r * c, z, (nr * s + na * c) / n, (na * s - nr * c) / n, nz / n);
};
// Two triangles for each cell of a grid of points [r, a, z, nr, na, nz].
const grid = (out, rows) => {
  for (let i = 1; i < rows.length; i++) {
    for (let j = 1; j < rows[i].length; j++) {
      for (const p of [rows[i - 1][j - 1], rows[i][j - 1], rows[i][j], rows[i - 1][j - 1], rows[i][j], rows[i - 1][j]]) vertex(out, ...p);
    }
  }
};
const STEPS = [0, 1, 2, 3, 4].map((i) => (i / 4) * (Math.PI / 2));

// A piece of a ring with rounded edges all round: its top, then the wall under its border.
export function slab(r0, r1, a0, a1) {
  const edge = STEPS.map((t) => BEVEL * (1 - Math.cos(t)));
  const radii = [...edge.map((d) => r0 + d), ...[1, 2, 3].map((i) => mix(r0 + BEVEL, r1 - BEVEL, i / 4)), ...edge.map((d) => r1 - d).reverse()];
  const inner = Math.max(2, Math.ceil((a1 - a0) / 3));
  const rows = radii.map((r) => {
    // The gap is as wide at the hub as at the rim.
    const inset = (GAP / 2 / r) / RAD, from = a0 + inset, to = a1 - inset, round = BEVEL / r / RAD;
    const angles = [...edge.map((d) => from + d / r / RAD), ...Array.from({ length: inner - 1 }, (_, i) => mix(from + round, to - round, (i + 1) / inner)), ...edge.map((d) => to - d / r / RAD).reverse()];
    return angles.map((a) => {
      const dr = Math.min(r - r0, r1 - r), da = Math.min(a - from, to - a) * RAD * r;
      const sr = clamp(1 - dr / BEVEL) * (r - r0 < r1 - r ? -1 : 1), sa = clamp(1 - da / BEVEL) * (a - from < to - a ? -1 : 1);
      const up = Math.sqrt(Math.max(0, 1 - sr * sr - sa * sa));
      return [r, a, BEVEL * (up - 1), sr, sa, up];
    });
  });
  const out = [];
  grid(out, rows);
  const last = rows[0].length - 1;
  const border = [...rows[0], ...rows.map((row) => row[last]), ...[...rows.at(-1)].reverse(), ...rows.map((row) => row[0]).reverse()];
  grid(out, [border.map(([r, a, z, nr, na]) => [r, a, z, nr, na, 0]), border.map(([r, a, , nr, na]) => [r, a, -DEPTH, nr, na, 0])]);
  return new Float32Array(out);
}

// A whole ring turned from a profile of [r, z, nr, nz]. teeth: the depth of the knurl.
export function lathe(profile, parts = 120, teeth = 0) {
  const out = [];
  grid(out, profile.map(([r, z, nr, nz]) => Array.from({ length: parts + 1 }, (_, i) => {
    const odd = i % 2 ? 1 : -1;
    return [r + (teeth && r > HUB ? (odd * teeth) / 2 : 0), (i * 360) / parts, z, nr, teeth && nr > 0.5 ? odd * 0.6 : 0, nz];
  })));
  return new Float32Array(out);
}

// The turned cap: slightly hollow, with a rounded edge.
function hubProfile() {
  const R = HUB - 3, top = (r) => 6 - 4 * (1 - (r / R) ** 2);
  const flat = [0, 0.25, 0.5, 0.75, 1].map((f) => { const r = f * (R - BEVEL); return [r, top(r), (-8 * r) / (R * R), 1]; });
  const z = top(R - BEVEL) - BEVEL;
  return [...flat, ...STEPS.slice(1).map((t) => [R - BEVEL + BEVEL * Math.sin(t), z + BEVEL * Math.cos(t), Math.sin(t), Math.cos(t)]), [R, -DEPTH, 1, 0]];
}
const rimProfile = () => [
  [259, -30, -1, 0], [259, -BEVEL, -1, 0],
  ...STEPS.map((t) => [263 - BEVEL * Math.cos(t), -BEVEL + BEVEL * Math.sin(t), -Math.cos(t), Math.sin(t)]),
  ...STEPS.map((t) => [RIM - 6 + 6 * Math.sin(t), -8 + 6 * Math.cos(t), Math.sin(t), Math.cos(t)]),
  [RIM, -34, 1, 0], [RIM - 6, -40, 0.7, -0.7],
];

// Per scene: tilt, turn, how far it has come apart, glow, grooves, opacity of the model, where the
// light stands (y), and where the wheel is when the section has no [data-anchor].
export const SCENES = {
  hero: { tilt: 26, turn: 0, apart: 0, glow: 1, groove: 0.7, a: 1, ly: -0.5, at: "side" },
  parts: { tilt: 52, turn: 28, apart: 1, glow: 0.7, groove: 1, a: 1, ly: -0.4, at: "side" },
  file: { tilt: 22, turn: 0, apart: 0, glow: 0.9, groove: 0.6, a: 1, ly: -0.5, at: "mid" },
  formats: { tilt: 40, turn: 40, apart: 0, glow: 0.4, groove: 0.6, a: 0, ly: -0.5, at: "side" },
  settings: { tilt: 30, turn: 0, apart: 0, glow: 0.6, groove: 0.5, a: 1, ly: -1, at: "side" },
  light: { tilt: 52, turn: 10, apart: 0, glow: 0.8, groove: 0.7, a: 1, ly: -0.2, at: "mid" },
  install: { tilt: 0, turn: 0, apart: 0, glow: 1, groove: 0.8, a: 1, ly: -0.3, at: "mid" },
  questions: { tilt: 60, turn: -20, apart: 0, glow: 0.25, groove: 0.4, a: 0, ly: -0.4, at: "mid" },
};
// x, y, side of the 520 box: parts of the width, the height and the shorter of the two.
const PLACES = {
  wide: { side: [0.7, 0.54, 0.82], mid: [0.5, 0.52, 0.72] },
  lying: { side: [0.74, 0.55, 0.9], mid: [0.5, 0.55, 0.85] },
  tall: { side: [0.5, 0.36, 0.72], mid: [0.5, 0.45, 0.8] },
  upright: { side: [0.5, 0.3, 0.86], mid: [0.5, 0.42, 0.9] },
};
export const shape = (w, h) => (w > h ? (h < 520 ? "lying" : "wide") : w < 700 ? "upright" : "tall");

const PRESETS = {
  photo: [{ name: "photo.jpg", size: 2400000 }],
  pdf: [{ name: "report.pdf", size: 900000 }],
  video: [{ name: "video.mp4", size: 48000000 }],
  three: [1, 2, 3].map((n) => ({ name: `photo-${n}.jpg`, size: 2400000 })),
};

const GROUND = `#version 300 es
precision highp float;
uniform vec2 view; uniform float scale; uniform vec4 wheel; uniform vec3 light; uniform vec3 paper;
uniform vec4 look; uniform vec2 band; uniform vec2 from; uniform vec3 deep;
out vec4 o;
float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main() {
  vec2 px = vec2(gl_FragCoord.x / scale, view.y - gl_FragCoord.y / scale);
  vec2 q = px - wheel.xy;
  float size = max(wheel.z, 1.0);
  float d = length(q) / size;
  float angle = atan(q.y, q.x);
  // Grooves of the wheel's own surface, running on into the room.
  float ring = d * 14.0;
  float wave = sin(ring * 6.2831853);
  float cut = smoothstep(0.86, 1.0, wave) * clamp(1.0 - fwidth(ring) * 2.0, 0.0, 1.0);
  float pool = exp(-dot(q - from * size * 0.35, q - from * size * 0.35) / (size * size * 0.9));
  float catchLight = pow(abs(cos(angle - atan(from.y, from.x))), 10.0);
  float nick = 0.75 + 0.25 * sin((angle - look.z) * 24.0 + floor(ring) * 2.4);
  vec3 c = vec3(${BASE.map((v) => v.toFixed(5)).join(", ")}) + mix(deep, light, pool * pool) * pool * look.x * ${GLOW};
  c += (deep * 0.5 + 0.5) * cut * nick * look.y * (0.15 + 0.85 * pool * catchLight) * ${GROOVE};
  // The soft shadow under the wheel.
  vec2 s = (q - vec2(-from.x * 0.08, 0.14) * size) / vec2(1.0, 0.86);
  c *= 1.0 - 0.6 * wheel.w * (1.0 - smoothstep(0.3, 0.68, length(s) / size));
  if (px.y >= band.x && px.y < band.y) c = paper - cut * nick * 0.06;
  o = vec4(c + (hash(gl_FragCoord.xy) - 0.5) * (2.0 / 255.0), 1.0);
}`;

const BODY_VERT = `#version 300 es
in vec3 pos; in vec3 normal;
uniform mat3 turn; uniform vec4 rect; uniform vec2 view; uniform float lift; uniform float wide;
out vec3 n; out vec3 along; out vec3 local; out float up;
void main() {
  vec3 q = turn * (pos * vec3(wide, wide, 1.0) + vec3(0.0, 0.0, lift)) * rect.z;
  float w = rect.w - q.z;
  // Depth has to go with 1 / w, or it is interpolated wrongly across a face.
  gl_Position = vec4(2.0 * (rect.x * w + q.x * rect.w) / view.x - w, w - 2.0 * (rect.y * w + q.y * rect.w) / view.y, 2.0 * w - 1.5 * rect.w, w);
  n = turn * normal;
  vec2 t = length(pos.xy) > 0.001 ? normalize(vec2(-pos.y, pos.x)) : vec2(1.0, 0.0);
  along = turn * vec3(t, 0.0);
  local = pos;
  up = normal.z;
}`;

const BODY_FRAG = `#version 300 es
precision highp float;
in vec3 n; in vec3 along; in vec3 local; in float up;
uniform sampler2D tex; uniform vec3 albedo; uniform vec3 hue; uniform vec3 light; uniform vec3 key;
uniform vec4 part; uniform vec2 uvScale; uniform float fade;
out vec4 o;
vec3 tone(vec3 c) { return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), 0.0, 1.0); }
float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main() {
  // part: outer radius, how lit the edge is, textured, brushed.
  vec4 face = texture(tex, local.xy * uvScale + 0.5) * part.z * smoothstep(0.5, 0.8, up);
  // A card has only its picture.
  if (part.w < 0.0) {
    // The card: its picture as painted, with its soft shadow.
    if (face.a < 0.02) discard;
    o = face * fade;
    return;
  }
  float r = length(local.xy);
  vec3 N = normalize(n);
  // On the walls of a gap the brushing runs along the normal: any other tangent, or specks.
  vec3 t = along - N * dot(N, along);
  vec3 T = normalize(dot(t, t) > 0.001 ? t : cross(N, vec3(0.0, 0.0, 1.0)) + vec3(0.001, 0.0, 0.0));
  vec3 B = cross(N, T);
  float groove = sin(r * 1.9) * clamp(1.0 - fwidth(r) * 0.6, 0.0, 1.0) * max(part.w, 0.0);
  N = normalize(N + B * groove * 0.07);
  vec3 L = normalize(key);
  vec3 H = normalize(L + vec3(0.0, 0.0, 1.0));
  float nh = max(dot(N, H), 0.08);
  float th = dot(T, H) / 0.55;
  float bh = dot(B, H) / 0.12;
  // Ward: a long highlight along the brushing.
  float gloss = exp(-(th * th + bh * bh) / (nh * nh)) * max(dot(N, L), 0.0);
  vec3 R = reflect(vec3(0.0, 0.0, -1.0), N);
  // The room: dark floor, grey walls, one soft strip above.
  vec3 env = mix(vec3(0.02), vec3(0.3), clamp(R.z * 0.5 + 0.5, 0.0, 1.0)) + vec3(0.5) * exp(-(R.y + 0.55) * (R.y + 0.55) * 25.0);
  float diffuse = 0.35 + 0.75 * max(dot(N, L), 0.0);
  vec3 c = albedo * diffuse + env * 0.16 + vec3(gloss * 0.55) * mix(vec3(1.0), light, 0.35);
  c += light * pow(1.0 - clamp(N.z, 0.0, 1.0), 2.0) * 0.35;
  float edge = smoothstep(part.x - 7.0, part.x - 1.0, r);
  c += hue * edge * part.y;
  c = tone(c);
  // The app's own picture on top, its colours as they are, with the shine over it.
  c = face.rgb * (0.82 + 0.25 * diffuse) + c * (1.0 - face.a) + vec3(gloss * 0.22) * face.a;
  c += (hash(gl_FragCoord.xy) - 0.5) * (2.0 / 255.0);
  o = vec4(c * fade, fade);
}`;

function renderer(canvas) {
  const gl = canvas.getContext("webgl2", { antialias: true, alpha: false });
  if (!gl) return null;
  const program = (vert, frag, names) => {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      gl.attachShader(p, s);
    }
    gl.bindAttribLocation(p, 0, "pos");
    gl.bindAttribLocation(p, 1, "normal");
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error("stage shader: " + gl.getProgramInfoLog(p));
    return { p, u: Object.fromEntries(names.map((k) => [k, gl.getUniformLocation(p, k)])) };
  };
  const ground = program(`#version 300 es
void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }`, GROUND, ["view", "scale", "wheel", "light", "paper", "look", "band", "from", "deep"]);
  const body = program(BODY_VERT, BODY_FRAG, ["turn", "rect", "view", "lift", "wide", "tex", "albedo", "hue", "light", "key", "part", "uvScale", "fade"]);
  const empty = gl.createVertexArray();
  const meshes = new Map();
  const mesh = (id, make) => {
    let m = meshes.get(id);
    if (!m) {
      const data = make(), vao = gl.createVertexArray(), buffer = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      for (const i of [0, 1]) {
        gl.enableVertexAttribArray(i);
        gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, i * 12);
      }
      meshes.set(id, (m = { vao, count: data.length / 6 }));
    }
    return m;
  };
  const anisotropy = gl.getExtension("EXT_texture_filter_anisotropic");
  const texture = () => {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    if (anisotropy) gl.texParameterf(gl.TEXTURE_2D, anisotropy.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(anisotropy.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    gl.generateMipmap(gl.TEXTURE_2D);
    return t;
  };
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.depthFunc(gl.LEQUAL);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  return {
    gl,
    face: texture(),
    card: texture(),
    upload(t, source) {
      if (!source.width) return;
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
      gl.generateMipmap(gl.TEXTURE_2D);
    },
    // f = { w, h, scale, wheel: [x, y, size, shadow], light, paper, look: [glow, groove, turn, 0], band, from }
    ground(f) {
      const width = Math.round(f.w * f.scale), height = Math.round(f.h * f.scale);
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      gl.viewport(0, 0, width, height);
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.BLEND);
      gl.useProgram(ground.p);
      gl.bindVertexArray(empty);
      gl.uniform2f(ground.u.view, f.w, height / f.scale);
      gl.uniform1f(ground.u.scale, f.scale);
      gl.uniform4fv(ground.u.wheel, f.wheel);
      gl.uniform3fv(ground.u.light, f.light);
      gl.uniform3fv(ground.u.deep, f.deep);
      gl.uniform3fv(ground.u.paper, f.paper);
      gl.uniform4fv(ground.u.look, f.look);
      gl.uniform2fv(ground.u.band, f.band);
      gl.uniform2fv(ground.u.from, f.from);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    // One object: its view, and its parts as { id, make, lift, albedo, hue, r1, edge, textured, brushed }.
    object(f, view, parts, tex, uvScale, fade) {
      gl.enable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.useProgram(body.p);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.uniformMatrix3fv(body.u.turn, true, view.m);
      gl.uniform4f(body.u.rect, view.x, view.y, view.k, view.d);
      gl.uniform2f(body.u.view, f.w, f.h);
      gl.uniform3fv(body.u.light, f.deep);
      gl.uniform3f(body.u.key, f.from[0], f.from[1], 0.8);
      gl.uniform2fv(body.u.uvScale, uvScale);
      gl.uniform1f(body.u.fade, fade);
      // A see-through object lays its depth down first, or its inner walls would show.
      for (const colour of fade < 1 ? [false, true] : [true]) {
        gl.colorMask(colour, colour, colour, colour);
        for (const p of parts) {
          const m = mesh(p.id, p.make);
          gl.bindVertexArray(m.vao);
          gl.uniform1f(body.u.lift, p.lift);
          gl.uniform1f(body.u.wide, p.wide ?? 1);
          gl.uniform3fv(body.u.albedo, p.albedo);
          gl.uniform3fv(body.u.hue, p.hue);
          gl.uniform4f(body.u.part, p.r1, p.edge, p.textured, p.brushed);
          gl.drawArrays(gl.TRIANGLES, 0, m.count);
        }
      }
    },
  };
}

const hex = (value) => [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16) / 255);
const number = (n) => [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];

// o: { canvas, wheel (what createWheel gave, or a promise of it), sections, text }.
// Returns null without WebGL2 or when the reader saves data: the page stays as it is.
export function startStage({ canvas, wheel, sections }) {
  const root = document.documentElement, still = matchMedia("(prefers-reduced-motion: reduce)");
  if (navigator.connection?.saveData) return null;
  let gl;
  try {
    gl = renderer(canvas);
  } catch (error) {
    console.warn(error);
  }
  if (!gl) return null;
  const list = [...(sections ?? document.querySelectorAll("[data-scene]"))].filter((s) => s.dataset.scene in SCENES);
  const css = getComputedStyle(root), token = (name, other) => { const v = css.getPropertyValue(name).trim(); return hex(v.length === 7 ? v : other); };
  const amber = token("--h0", "#f2b632"), metal = token("--disc", "#1d1d1f"), steel = token("--control", "#6f6f75"), paper = token("--paper", "#eef0f3");
  const events = new AbortController(), listen = (target, name, fn, more) => target?.addEventListener(name, fn, { signal: events.signal, ...more });
  const springs = new Map(), card = document.createElement("canvas");
  let real = null, source = null, gone = false, flat = false, queued = 0, last = 0, spare = 0, frames = 0, slow = 0, quality = 1;
  let stale = true, view = null, pieces = [], sectors = [], alpha = 0;
  let pointer = null, drag = null, over = null, held = null, size = 1, focused = false;
  let filed = false, onPlace = () => {}, onDrop = () => {};
  const colour = { from: amber, to: amber, now: amber, w: 1, name: "" };

  const schedule = () => { if (!queued && !gone && !document.hidden) queued = requestAnimationFrame(frame); };
  const of = (id, start = 0) => {
    let s = springs.get(id);
    if (!s) springs.set(id, (s = { x: start, v: 0, wait: 0 }));
    return s;
  };
  // The flat canvas keeps its box and its keyboard: the model only stands in for its picture.
  const hideFlat = (hidden) => {
    if (!source) return;
    source.style.opacity = hidden ? "0" : "";
    source.style.pointerEvents = hidden ? "none" : "";
    // The model shows the picture larger than the flat canvas is: it is drawn finer for that.
    if (Boolean(source.dataset.zoom) === hidden) return;
    if (hidden) source.dataset.zoom = "1.5";
    else delete source.dataset.zoom;
    real?.draw();
  };
  const adopt = (next) => {
    if (next === source) return;
    hideFlat(false);
    source = next;
    stale = true;
    listen(source, "focus", () => { focused = source.matches(":focus-visible"); schedule(); });
    listen(source, "blur", () => { focused = false; schedule(); });
    if (source.parentElement) source.parentElement.style.touchAction = "pan-y";
  };
  Promise.resolve(wheel).then((w) => {
    if (!w || gone) return;
    real = w;
    adopt(w.canvas);
    schedule();
  }).catch((error) => console.warn(error));
  for (const a of document.querySelectorAll("[data-anchor]")) a.style.touchAction = "pan-y";

  // Where the wheel is and how it looks for this scroll position.
  function scene(w, h) {
    const tops = list.map((s, i) => (i ? s.getBoundingClientRect().top + scrollY : 0));
    const t = list.length ? progress(scrollY, tops) : 0, i = Math.floor(t);
    const name = (j) => list[j]?.dataset.scene ?? "hero";
    const j = Math.min(i + 1, Math.max(0, list.length - 1));
    const blend = still.matches ? Math.round(t - i) : smooth(clamp((t - i - 0.4) / 0.6));
    const a = SCENES[name(i)], b = SCENES[name(j)];
    const rect = (k, look) => {
      const anchor = list[k]?.querySelector("[data-anchor]")?.getBoundingClientRect();
      if (anchor?.width) return { x: anchor.left + anchor.width / 2, y: anchor.top + anchor.height / 2, size: Math.min(anchor.width, anchor.height || anchor.width) };
      const [x, y, s] = PLACES[shape(w, h)][look.at];
      return { x: w * x, y: h * y, size: Math.min(w, h) * s };
    };
    // A scene without the model has no place of its own: the wheel fades where it is.
    const here = rect(i, a), there = rect(j, b), from = a.a ? here : there, to = b.a ? there : here, out = {};
    for (const k of ["tilt", "turn", "apart", "glow", "groove", "a", "ly"]) out[k] = mix(a[k], b[k], blend);
    out.x = mix(from.x, to.x, blend);
    out.y = mix(from.y, to.y, blend);
    out.size = mix(from.size, to.size, blend);
    out.name = blend < 0.5 ? name(i) : name(j);
    if (still.matches) Object.assign(out, { tilt: SCENES[out.name].tilt && 18, turn: 0 });
    return out;
  }

  function draw(dt) {
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return false;
    const s = scene(w, h);
    let moving = false;
    // The wheel that held a file is the everyday one again once its scene is left.
    if (filed && !held && s.name !== "file") {
      filed = false;
      real?.home();
    }
    const state = real?.state();
    // While closed, the pieces stay as they last were.
    if (state?.sectors?.length) sectors = state.sectors;
    const steps = [];
    spare = Math.min(spare + dt, 0.1);
    for (; spare >= 1 / 120; spare -= 1 / 120) steps.push(1 / 120);
    // A spring run for this frame, or set at once without motion.
    const run = (id, target, stiffness, start) => {
      const sp = of(id, start);
      if (still.matches) {
        sp.x = target;
        sp.v = sp.wait = 0;
        return target;
      }
      let busy = sp.wait > 0 || sp.x !== target || sp.v !== 0;
      for (const step of steps) {
        if (sp.wait > 0) sp.wait -= step;
        else busy = spring(sp, target, stiffness, step);
      }
      moving ||= busy;
      return sp.x;
    };
    const yaw = drag?.turning ? of("yaw").x : run("yaw", 0, 30), pitch = drag?.turning ? of("pitch").x : run("pitch", 0, 30);
    const apart = run("apart", s.apart, 90), scale = run("size", size, 120, 1);
    const lx = run("lx", still.matches || !pointer ? -0.4 : clamp((pointer.x - s.x) / w * 2, -1, 1), 60, -0.4);
    const ly = run("ly", still.matches || !pointer ? s.ly : clamp((pointer.y - s.y) / h * 2, -1, 1), 60, -0.5);
    // The rim closes round the inner ring; an opened ring fans out beyond it. The scale never
    // changes with it: what is under the pointer stays there.
    const outer = sectors.length ? Math.max(...sectors.filter((p) => !p[0]).map((p) => p[4])) : 171;
    const wide = run("rim", (outer + 10) / 259, 120, (outer + 10) / 259);
    view = { x: s.x, y: s.y, k: (s.size / 440) * scale, d: h / 2 / TAN, m: rotation(s.tilt + pitch, yaw, s.turn) };
    alpha = s.a;

    // The colour of the place pointed at; the install scene is always amber.
    const pointed = sectors.findLast((p) => p[6]);
    const target = s.name !== "install" && (held || over || focused) && pointed ? number(pointed[5]) : amber;
    if (target.join() !== colour.to.join()) Object.assign(colour, { from: colour.now, to: target, w: still.matches ? 1 : 0 });
    colour.w = Math.min(1, colour.w + dt / 0.4);
    colour.now = mixColour(colour.from, colour.to, smooth(colour.w));
    moving ||= colour.w < 1;
    const glow = `rgb(${colour.now.map((c) => Math.round(c * 255)).join(" ")})`;
    if (glow !== colour.name) root.style.setProperty("--glow", (colour.name = glow));

    const band = list.find((e) => e.dataset.scene === "formats")?.getBoundingClientRect();
    const f = {
      w, h, light: colour.now, deep: deepen(colour.now), paper, from: [lx, ly],
      scale: Math.min(devicePixelRatio || 1, 2) * quality,
      wheel: [s.x, s.y, s.size * scale, flat ? 0 : s.a],
      look: [s.glow, s.groove, (s.turn + yaw) * RAD, 0],
      band: band ? [band.top, band.bottom] : [0, 0],
    };
    gl.ground(f);
    pieces = [];
    const on = !flat && s.a > 0.01;
    // The page stands its flat picture in while the model is not there.
    root.classList.toggle("has-3d", !flat);
    hideFlat(!flat);
    if (on) {
      if (stale && source?.width) {
        gl.upload(gl.face, source);
        stale = false;
      }
      const count = [0, 0, 0], dim = [0, 0, 0];
      const part = (id, make, lift, albedo, hue = dim, r1 = RIM, edge = 0, textured = 0, brushed = 1) => ({ id, make, lift, albedo, hue, r1, edge, textured, brushed });
      const dark = metal.map((c) => c * 0.5);
      const parts = [
        { ...part("back", () => lathe([[0, -40, 0, -1], [RIM - 6, -40, 0, -1]]), -30 * apart, dark), wide },
        { ...part("floor", () => lathe([[0, -24, 0, 1], [260, -24, 0, 1]]), -30 * apart, dark), wide },
        { ...part("rim", () => lathe(rimProfile(), 180), 0, steel.map((c) => c * 0.6), colour.now, RIM, focused ? 0.9 : 0.06), wide },
        part("hub", () => lathe(hubProfile()), 130 * apart, steel.map((c) => c * 0.4), colour.now, HUB - 3, 0.2, 1),
      ];
      pieces.push({ layer: 0, place: 0, r0: 0, r1: HUB, a0: 0, a1: 360, z: 4 + 130 * apart });
      const live = new Set();
      for (const [layer, a0, a1, r0, r1, hue, selected] of sectors) {
        const place = count[layer]++, id = [layer, a0, a1, r0, r1].map(Math.round).join(":");
        live.add(id);
        const fresh = !springs.has(id), sp = of(id, -DEPTH);
        // A ring that opens rises one piece after another.
        if (fresh && !still.matches) sp.wait = place * 0.045;
        const pressed = drag?.hit && !drag.turning && drag.hit.layer === layer + 1 && drag.hit.place === place;
        // A closed wheel has no places: they sink under the floor, and do not lie there blank.
        const z = run(id, state?.open === false ? -30 : pressed ? -6 : selected ? 14 : held ? 6 : 0, 260);
        const lift = z + (layer ? 20 : 65) * apart;
        const inner = r0 + 1, outer = r1 - 1;
        parts.push(part(id, () => slab(inner, outer, a0, a1), lift, metal, number(hue), outer, selected ? 0.9 : 0.16, 1));
        pieces.push({ layer: layer + 1, place, r0: inner, r1: outer, a0, a1, z: lift });
      }
      for (const id of springs.keys()) if (id.includes(":") && !live.has(id)) springs.delete(id);
      gl.object(f, view, parts, gl.face, [1 / 520, 1 / 520], s.a);
    }
    if (held) {
      const vx = run("cardx", 0, 80), vy = run("cardy", 0, 80);
      // Below and beside the pointer, so that the place under it can be read.
      const flatView = { x: held.x + 72, y: held.y + 92, k: 1, d: h / 2 / TAN, m: rotation(clamp(vy, -35, 35) + 18, clamp(vx, -35, 35), 0) };
      const face = { id: "card", make: () => cardMesh(), lift: 0, albedo: [0.1, 0.1, 0.11], hue: colour.now, r1: 999, edge: 0, textured: 1, brushed: -1 };
      gl.object(f, flatView, [face], gl.card, [1 / 132, 1 / 164], 1);
    }
    // What stands out, for the browser test.
    canvas.dataset.raised = pieces.filter((p) => p.layer && p.z > 7 + 20 * apart).map((p) => `${p.layer}:${p.place}`).join();
    canvas.dataset.held = held?.kind ?? "";
    lines(w, apart, on, wide);
    return moving;
  }

  function cardMesh() {
    const x = 66, y = 82, out = [];
    for (const [a, b] of [[-x, -y], [x, -y], [x, y], [-x, -y], [x, y], [-x, y]]) out.push(a, b, 0, 0, 0, 1);
    return new Float32Array(out);
  }
  // The card in the hand looks like the cards under the wheel: dark face, its colour on the top
  // edge, some thickness and a shadow. Twice its size on screen.
  function paintCard(kind) {
    const chip = document.querySelector(`[data-preset="${kind}"]`), look = getComputedStyle(chip);
    card.width = 264;
    card.height = 328;
    const c = card.getContext("2d");
    const shape = (x, y) => {
      c.beginPath();
      c.roundRect(x, y, 224, 288, 20);
    };
    c.shadowColor = "rgb(0 0 0 / 55%)";
    c.shadowBlur = 24;
    c.shadowOffsetY = 10;
    c.fillStyle = "#0c0c0e";
    shape(20, 18);
    c.fill();
    c.shadowColor = "transparent";
    c.save();
    shape(12, 8);
    c.fillStyle = look.backgroundColor;
    c.fill();
    c.clip();
    c.fillStyle = look.borderTopColor;
    c.fillRect(12, 8, 224, 18);
    c.restore();
    shape(12, 8);
    c.strokeStyle = look.borderLeftColor;
    c.lineWidth = 2;
    c.stroke();
    const words = (selector, y, font) => {
      const part = chip.querySelector(selector), style = getComputedStyle(part);
      c.fillStyle = style.color;
      c.font = `${font} ${style.fontFamily}`;
      c.fillText(part.textContent, 32, y, 188);
    };
    words(".chip-name", 236, "600 30px");
    words(".chip-meta", 272, "400 24px");
    gl.upload(gl.card, card);
  }

  // The line of text of each part ends on that part. --px and --py are from the element's corner.
  function lines(w, apart, on, wide) {
    const ends = [[HUB - 10, 4 + 130 * apart], [150, 65 * apart], [(RIM - 4) * wide, -4]];
    [...document.querySelectorAll("[data-part-line]")].forEach((line, order) => {
      const i = Number(line.dataset.partLine || order), end = ends[i];
      if (!end || !on || apart < 0.6) return void delete line.dataset.part;
      line.dataset.part = i;
      const box = line.getBoundingClientRect();
      // The side of the wheel that faces the words.
      const [x, y] = project([box.left + box.width / 2 < view.x ? -end[0] : end[0], 0, end[1]], view);
      line.style.setProperty("--px", `${Math.round(x - box.left)}px`);
      line.style.setProperty("--py", `${Math.round(y - box.top)}px`);
    });
  }

  function frame(now) {
    queued = 0;
    const gap = last ? now - last : 16;
    last = now;
    try {
      const moving = draw(Math.min(gap / 1000, 0.1));
      canvas.dataset.frames = ++frames;
      // Smaller pictures when frames are late while things move.
      if (moving && gap < 200) {
        slow = slow * 0.9 + gap * 0.1;
        if (slow > 20 && quality > 0.5) {
          quality = Math.max(0.5, quality * 0.8);
          slow = 16;
        }
      }
      if (moving) schedule();
      else {
        last = 0;
        // At rest the picture is drawn once more, as sharp as the screen.
        if (quality < 1) {
          const slowed = quality;
          quality = 1;
          draw(0);
          quality = slowed;
        }
      }
    } catch (error) {
      off();
      console.warn(error);
    }
  }

  function off() {
    if (gone) return;
    gone = true;
    cancelAnimationFrame(queued);
    events.abort();
    resized.disconnect();
    hideFlat(false);
    root.classList.remove("has-3d");
    root.style.removeProperty("--glow");
    canvas.style.display = "none";
    for (const line of document.querySelectorAll("[data-part-line]")) delete line.dataset.part;
  }

  const hitAt = (x, y) => (view && !flat && alpha > 0.5 ? cast(ray(x, y, view), pieces) : null);
  const boxed = (hit) => {
    const box = source.getBoundingClientRect();
    return [(hit.u * box.width) / 520, (hit.v * box.height) / 520];
  };
  // Whatever the pointer is over, the real wheel is told, and the page if the place changed.
  function tell(hit) {
    const was = over;
    over = hit;
    canvas.dataset.over = hit ? `${hit.layer}:${hit.place}` : "";
    if (hit) real?.point(hit.u, hit.v);
    else if (was) real?.leave();
    if (hit?.place !== was?.place || hit?.layer !== was?.layer) onPlace(hit ? hit.place : null);
  }
  const taken = (event) => event.target.closest?.("a, button, input, select, textarea, label, summary, header, [data-part-line]");

  listen(window, "pointermove", (event) => {
    pointer = { x: event.clientX, y: event.clientY };
    if (drag && event.pointerId === drag.id) {
      const dx = pointer.x - drag.x, dy = pointer.y - drag.y;
      if (!drag.turning && Math.hypot(pointer.x - drag.x0, pointer.y - drag.y0) > 6) drag.turning = !still.matches;
      if (drag.turning) {
        const yaw = of("yaw"), pitch = of("pitch"), dt = Math.max(event.timeStamp - drag.at, 8) / 1000;
        const ny = clamp(yaw.x + dx * 0.3, -50, 50), np = clamp(pitch.x - (event.pointerType === "touch" ? 0 : dy * 0.35), -45, 45);
        // The speed of the hand is what the spring is let go with.
        yaw.v = (ny - yaw.x) / dt;
        pitch.v = (np - pitch.x) / dt;
        yaw.x = ny;
        pitch.x = np;
      }
      Object.assign(drag, { x: pointer.x, y: pointer.y, at: event.timeStamp });
    } else if (event.pointerType !== "touch" && !held) tell(taken(event) ? null : hitAt(pointer.x, pointer.y));
    schedule();
  }, { passive: true });
  listen(window, "pointerdown", (event) => {
    if (event.button !== 0 || held || taken(event)) return;
    const hit = hitAt(event.clientX, event.clientY);
    if (!hit) return;
    // A mouse drag on the model must not select the page's text.
    if (event.pointerType !== "touch") event.preventDefault();
    drag = { id: event.pointerId, x: event.clientX, y: event.clientY, x0: event.clientX, y0: event.clientY, at: event.timeStamp, turning: false, hit };
    if (event.pointerType !== "touch") tell(hit);
    schedule();
  });
  const end = (event, cancelled) => {
    if (!drag || event.pointerId !== drag.id) return;
    const { turning, hit, at } = drag;
    drag = null;
    // A hand that rested before letting go gives no speed.
    if (turning && event.timeStamp - at > 80) of("yaw").v = of("pitch").v = 0;
    if (!turning && !cancelled) {
      // Not a keyboard's focus: no ring round the wheel.
      source?.focus({ preventScroll: true, focusVisible: false });
      real?.press(hit.u, hit.v);
      real?.release();
    }
    schedule();
  };
  listen(window, "pointerup", (event) => end(event, false));
  listen(window, "pointercancel", (event) => end(event, true));
  listen(window, "scroll", schedule, { passive: true });
  listen(window, "resize", schedule);
  listen(document, "visibilitychange", () => {
    cancelAnimationFrame(queued);
    queued = last = 0;
    schedule();
  });
  listen(still, "change", schedule);
  listen(canvas, "webglcontextlost", off);
  const resized = new ResizeObserver(schedule);
  resized.observe(document.body);
  schedule();

  return {
    touch(next) {
      if (!real && next) adopt(next);
      if (next === source) stale = true;
      schedule();
    },
    setFlat(on) {
      flat = Boolean(on);
      if (flat) tell(null);
      stale = true;
      schedule();
    },
    setLook({ size: percent, icon, weight, places }) {
      if (percent) size = clamp(percent / 100, 0.8, 1.5);
      real?.setLook({ icon, weight, places });
      schedule();
    },
    hold(kind, x, y) {
      if (kind && PRESETS[kind]) {
        const at = { x: x ?? view?.x ?? 0, y: y ?? view?.y ?? 0 };
        if (held?.kind !== kind) {
          real?.setFiles(PRESETS[kind]);
          filed = true;
          paintCard(kind);
        } else {
          // The card leans against the way it is carried.
          of("cardx").x = clamp(of("cardx").x + (at.x - held.x) * 0.6, -35, 35);
          of("cardy").x = clamp(of("cardy").x - (at.y - held.y) * 0.6, -35, 35);
        }
        held = { kind, ...at };
        tell(hitAt(at.x, at.y));
      } else if (held) {
        const { kind: had } = held, hit = hitAt(x ?? held.x, y ?? held.y);
        held = null;
        if (hit && hit.layer && source) {
          real?.dropAt(...boxed(hit));
          onDrop({ kind: had, place: hit.place });
        } else {
          filed = false;
          real?.home();
        }
        over = null;
      }
      schedule();
    },
    hitAt,
    onPlace(fn) { onPlace = fn; },
    onDrop(fn) { onDrop = fn; },
  };
}
