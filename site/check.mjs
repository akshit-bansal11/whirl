// Static checks on the sources and on out/. Run after build.mjs. Node standard library only.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const read = (p) => readFileSync(dir + p, "utf8");
const problems = [];
const fail = (m) => problems.push(m);
const facts = JSON.parse(read("facts.json"));
const sources = ["template.html", "404.template.html", "app.js", "ui.js", "stage.js", "build.mjs"].map((p) => [p, read(p)]);
const all = sources.map(([, s]) => s).join("\n");

// out/ is what gets uploaded and deployed: this check only reads it, and proves that at the end.
const hashOut = () => {
  const h = createHash("sha256");
  for (const p of readdirSync(dir + "out", { recursive: true }).map(String).sort()) {
    if (statSync(dir + "out/" + p).isFile()) h.update(p + "\0").update(readFileSync(dir + "out/" + p));
  }
  return h.digest("hex");
};
const before = hashOut();

// The first screen has one button before a release, and the download beside it after one.
// Both are tried in a folder of their own.
const exe = facts.repo + "/releases/download/v9.9.9/Whirl-9.9.9-x64-setup.exe";
for (const [state, release, want] of [
  ["no release", {}, [facts.repo]],
  ["released", { tag_name: "v9.9.9", assets: [{ name: "Whirl-9.9.9-x64-setup.exe", size: 1, browser_download_url: exe }] }, [exe, facts.repo]],
]) {
  const tmp = mkdtempSync(tmpdir() + "/whirl-check-");
  writeFileSync(tmp + "/release.json", JSON.stringify(release));
  execFileSync(process.execPath, [dir + "build.mjs", tmp + "/out"], { env: { ...process.env, RELEASE_JSON: tmp + "/release.json" }, stdio: "ignore" });
  const actions = readFileSync(tmp + "/out/index.html", "utf8").match(/<div class="hero-actions">([\s\S]*?)<\/div>/)[1];
  const links = [...actions.matchAll(/href="([^"]*)"/g)].map((m) => m[1]);
  if (links.join(" ") !== want.join(" ")) fail(`${state}: buttons lead to ${links.join(" ")}`);
}

// Every text key exists in every language, and every key is used.
const leaves = (o, p = "") => Object.entries(o).flatMap(([k, v]) => (typeof v === "object" ? leaves(v, p + k + ".") : [p + k]));
const used = new Set([
  ...[...all.matchAll(/\{\{([\w.]+)\}\}/g)].map((m) => m[1]).filter((k) => !/^(build|facts|release)\./.test(k)),
  ...[...all.matchAll(/\bL\(([^()]*(?:\([^()]*\))?[^()]*)\)/g)].flatMap((m) => [...m[1].matchAll(/"([a-z]+\.[\w.]+)"/gi)].map((x) => x[1])),
  ...[...(read("app.js") + read("ui.js")).matchAll(/"(ui\.\w+)"/g)].map((m) => "app." + m[1]),
  // build.mjs picks these four by name.
  ...["installer", "installed", "memory", "openTime"].map((k) => `light.${k}Label`),
]);
const en = leaves(JSON.parse(read("i18n/en.json")));
// The page looks these up by the id of the picked item.
for (const k of en) if (k.startsWith("app.actions.")) used.add(k);
for (const k of used) if (!en.includes(k)) fail(`text key missing: ${k}`);
for (const k of en) if (!used.has(k)) fail(`text key unused: ${k}`);
for (const f of readdirSync(dir + "i18n")) {
  const keys = leaves(JSON.parse(read("i18n/" + f)));
  for (const k of en) if (!keys.includes(k)) fail(`${f}: no ${k}`);
}

// No hard-coded text.
for (const [name, src] of sources.slice(0, 2)) {
  const bare = src.replace(/<!--[\s\S]*?-->/g, "").replace(/<(style|script)\b[\s\S]*?<\/\1>/g, "").replace(/\{\{[\w.]+\}\}/g, "");
  for (const m of bare.matchAll(/>([^<>]*\p{L}[^<>]*)</gu)) fail(`${name}: hard-coded text "${m[1].trim()}"`);
  for (const m of src.matchAll(/\s(aria-label|alt|title|placeholder)="(?!\{\{)([^"]+)"/g)) fail(`${name}: hard-coded ${m[1]} "${m[2]}"`);
}
for (const name of ["app.js", "ui.js", "stage.js"]) for (const m of read(name).matchAll(/(textContent|placeholder|title|ariaLabel)\s*=\s*(["'`])[^"'`]*\p{L}[^"'`]*\2/gu)) fail(`${name}: hard-coded text: ${m[0]}`);

// The built pages: tags, ids, links, CSP hashes.
const pages = readdirSync(dir + "out", { recursive: true }).map(String).filter((p) => p.endsWith(".html"));
// The host's header and the page's own policy both apply, so what they let run and connect is one.
const hosted = JSON.parse(read("../vercel.json")).headers.flatMap((h) => h.headers).find((h) => h.key === "Content-Security-Policy").value;
const directive = (policy, name) => policy.split(";").map((d) => d.trim()).find((d) => d.startsWith(name + " "));
const VOID = new Set("area base br col embed hr img input link meta source track wbr".split(" "));
for (const page of pages) {
  const html = read("out/" + page);
  if (html.includes("{{")) fail(`${page}: unfilled placeholder`);
  const style = html.match(/<style>([\s\S]*?)<\/style>/)?.[1] ?? "";
  if (!html.includes(`'sha256-${createHash("sha256").update(style).digest("base64")}'`)) fail(`${page}: CSP hash does not match the style`);
  const own = html.match(/http-equiv="Content-Security-Policy" content="([^"]*)"/)?.[1] ?? "";
  for (const name of ["script-src", "connect-src"]) {
    if (directive(own, name) !== directive(hosted, name)) fail(`${page}: ${name} is not that of vercel.json`);
  }
  if (/\sstyle="|\son\w+="/.test(html)) fail(`${page}: inline style or handler`);
  const markup = html.replace(/<!--[\s\S]*?-->/g, "").replace(/(<(style|script)\b[^>]*>)[\s\S]*?(<\/\2>)/g, "$1$3");
  const stack = [];
  for (const [, close, tag, attrs] of markup.matchAll(/<(\/?)([a-zA-Z][\w-]*)((?:[^>"]|"[^"]*")*)>/g)) {
    if (close) { const open = stack.pop(); if (open !== tag) { fail(`${page}: </${tag}> closes <${open}>`); break; } }
    else if (!VOID.has(tag) && !attrs.endsWith("/")) stack.push(tag);
  }
  if (stack.length) fail(`${page}: not closed: ${stack.join(" ")}`);
  const ids = [...markup.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]);
  for (const id of ids) if (ids.indexOf(id) !== ids.lastIndexOf(id)) fail(`${page}: id twice: ${id}`);
  for (const [, , link] of markup.matchAll(/\s(href|src|srcset|aria-controls)="([^"]*)"/g)) {
    if (/^https:\/\//.test(link)) continue;
    if (link.startsWith("#")) { if (!ids.includes(link.slice(1))) fail(`${page}: no anchor ${link}`); continue; }
    if (ids.includes(link)) continue;
    const [path, anchor] = link.split("#");
    if (anchor && !read("out/index.html").includes(` id="${anchor}"`)) fail(`${page}: no anchor ${link}`);
    const local = path.startsWith("/") ? "out/" + path.slice(new URL(facts.base).pathname.length) : new URL(path, "file:///out/" + page).pathname.slice(1);
    if (!existsSync(dir + (local.endsWith("/") || local === "" ? local + "index.html" : local))) fail(`${page}: broken link ${link}`);
  }
}

// The eight scenes and what the stage reads from the page.
const index = read("out/index.html");
const scenes = [...index.matchAll(/data-scene="(\w+)"/g)].map((m) => m[1]).join(" ");
if (scenes !== "hero parts file formats settings light install questions") fail(`scenes: ${scenes}`);
if ((index.match(/ data-anchor/g) ?? []).length < 6) fail("anchors are missing");
if ([...index.matchAll(/data-part-line="(\d)"/g)].map((m) => m[1]).join("") !== "012") fail("part lines are not 0, 1, 2");

// Budgets. The first view is what is loaded before the wheel's own program (wheel.wasm).
const size = (p) => statSync(dir + "out/" + p).size;
const scripts = readdirSync(dir + "out").filter((p) => p.endsWith(".js"));
for (const p of ["app.js", "ui.js", "stage.js", "wheel.js"]) if (!scripts.includes(p)) fail(`not built: ${p}`);
const own = scripts.reduce((n, p) => n + size(p), 0);
const fontBytes = size("fonts/Archivo-latin.woff2");
if (fontBytes > 90 * 1024) fail(`page fonts over 90 KB: ${fontBytes}`);
const first = size("index.html") + size("favicon.svg") + size("grain.svg") + fontBytes + own + (existsSync(dir + "out/img/wheel.png") ? size("img/wheel.png") : 0);
console.log(`first view ${first} bytes, scripts ${own} bytes, text strings ${en.length}`);
if (first > 250 * 1024) fail(`first view over 250 KB: ${first}`);
if (own > 100 * 1024) fail(`scripts over 100 KB: ${own}`);

// The stage's maths. A point on a piece, projected and hit by a ray through it, is that piece.
const stage = await import("./stage.js");
const piece = (layer, place, a0, a1, r0, r1, z) => ({ layer, place, a0, a1, r0, r1, z });
for (let n = 0; n < 50; n++) {
  const view = { x: 300 + n * 13, y: 200 + n * 7, k: 0.6 + (n % 7) * 0.2, d: 1800, m: stage.rotation((n % 11) * 7 - 10, (n % 9) * 12 - 48, n * 37) };
  const places = 4 + (n % 7), width = 360 / places, place = n % places, z = (n % 5) * 20;
  const ring = Array.from({ length: places }, (_, i) => piece(1, i, (i - 0.5) * width, (i + 0.5) * width, 66, 171, i === place ? z : 0));
  const a = (place * width * Math.PI) / 180, want = [120 * Math.sin(a), -120 * Math.cos(a)];
  const [sx, sy] = stage.project([...want, z], view);
  const hit = stage.cast(stage.ray(sx, sy, view), ring);
  if (!hit || hit.place !== place || Math.hypot(hit.u - 260 - want[0], hit.v - 260 - want[1]) > 0.01) {
    fail(`ray casting: pose ${n} wants place ${place}, got ${JSON.stringify(hit)}`);
  }
}
const sp = { x: 0, v: 0 };
let steps = 0, most = 0;
while (stage.spring(sp, 1, 200, 1 / 120) && steps++ < 600) most = Math.max(most, sp.x);
if (sp.x !== 1 || most > 1.0001 || steps >= 600) fail(`spring: at ${sp.x} after ${steps} steps, most ${most}`);
for (const data of [stage.slab(66, 171, -18, 18), stage.lathe([[0, 0, 0, 1], [60, 0, 0, 1]])]) {
  let bad = data.length === 0 || data.length % 18 !== 0;
  for (let i = 0; i < data.length; i += 6) bad ||= !(Math.abs(Math.hypot(data[i + 3], data[i + 4], data[i + 5]) - 1) < 1e-3);
  if (bad) fail("a mesh of the stage is broken");
}
const mixed = stage.mixColour([1, 0, 0], [0, 0, 1], 0);
if (mixed.some((v, i) => Math.abs(v - [1, 0, 0][i]) > 0.01)) fail(`mixColour: ${mixed}`);
if (stage.progress(150, [0, 100, 200]) !== 1.5) fail("progress counts wrongly");
const [r, g] = stage.deepen([0xf2 / 255, 0xb6 / 255, 0x32 / 255]), [gr, gg] = stage.deepen([0x7a / 255, 0xc8 / 255, 0x3c / 255]);
if (!(r > g * 1.4 && gg > gr)) fail("the dark end of a light has the wrong hue");
if (stage.shape(844, 390) !== "lying" || stage.shape(390, 844) !== "upright") fail("shape is wrong");

// Contrast (WCAG 2.2: 4.5 for text).
const lum = (h) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const c = facts.colors;
// The light behind the text at its brightest: a fifth of a hue over the ground.
const lit = (hue) => "#" + [1, 3, 5].map((i) => Math.round(0.2 * parseInt(hue.slice(i, i + 2), 16) + 0.8 * parseInt(c.hub.slice(i, i + 2), 16)).toString(16).padStart(2, "0")).join("");
const pairs = [
  [c.text, c.hub], [c.text, c.disc], [c.sub, c.hub], [c.sub, c.disc], [c.text, "#252528"], [c.sub, "#252528"],
  ...c.hues.flatMap((h) => [[h, c.disc], [c.text, lit(h)], [c.sub, lit(h)]]),
  [c.hub, c.hues[0]], [c.ink, c.paper], [c.inkSub, c.paper], [c.paper, c.ink], [c.paper, c.inkSub], [c.ink, c.hues[0]],
];
// Text over the stage's light, at its brightest.
const byte = (v) => Math.round(Math.min(1, v) * 255).toString(16).padStart(2, "0");
for (const h of c.hues) {
  const lit = "#" + stage.BASE.map((b, i) => byte(b + (parseInt(h.slice(1 + i * 2, 3 + i * 2), 16) / 255) * stage.GLOW + stage.GROOVE)).join("");
  pairs.push([c.text, lit], ["#c4c4ca", lit]);
}
// The pairs are those of the style sheet.
const style = read("style.css");
for (const [token, value] of [["bg", c.hub], ["text", c.text], ["sub", c.sub], ["paper", c.paper], ["ink", c.ink], ["ink-sub", c.inkSub]]) {
  if (!style.includes(`--${token}: ${value};`)) fail(`style.css: --${token} is not ${value}`);
}
for (const [fg, bg] of pairs) if (ratio(fg, bg) < 4.5) fail(`contrast ${fg} on ${bg}: ${ratio(fg, bg).toFixed(2)}`);

// What the first screen asks for before the wheel's module, as sent without compression.
const first = ["index.html", "app.js", "ui.js", "stage.js", "wheel.js", "favicon.svg", "grain.svg", "fonts/Archivo-latin.woff2", "img/wheel.png"].reduce((sum, p) => sum + statSync(dir + "out/" + p).size, 0);
console.log(`first view: ${first} bytes`);
if (first >= 250000) fail(`first view is ${first} bytes, the limit is 250,000`);

if (hashOut() !== before) fail("the check changed site/out");

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("static checks passed");
