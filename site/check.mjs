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
const sources = ["template.html", "404.template.html", "app.js", "scene.js", "build.mjs"].map((p) => [p, read(p)]);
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
  ...[...(read("app.js") + read("scene.js")).matchAll(/"(ui\.\w+)"/g)].map((m) => "app." + m[1]),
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
  for (const m of src.matchAll(/\s(aria-label|alt|title|placeholder)="(?!\{\{)([^"]*)"/g)) fail(`${name}: hard-coded ${m[1]} "${m[2]}"`);
}
for (const name of ["app.js", "scene.js"]) for (const m of read(name).matchAll(/(textContent|placeholder|title|ariaLabel)\s*=\s*(["'`])[^"'`]*\p{L}[^"'`]*\2/gu)) fail(`${name}: hard-coded text: ${m[0]}`);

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

// Budgets. The first view is what is loaded before the wheel's own program (wheel.wasm).
const size = (p) => statSync(dir + "out/" + p).size;
const scripts = readdirSync(dir + "out").filter((p) => p.endsWith(".js"));
for (const p of ["app.js", "scene.js", "wheel.js"]) if (!scripts.includes(p)) fail(`not built: ${p}`);
const own = scripts.reduce((n, p) => n + size(p), 0);
const first = size("index.html") + size("favicon.svg") + own + (existsSync(dir + "out/img/wheel.png") ? size("img/wheel.png") : 0);
console.log(`first view ${first} bytes, scripts ${own} bytes, text strings ${en.length}`);
if (first > 180 * 1024) fail(`first view over 180 KB: ${first}`);
if (own > 60 * 1024) fail(`scripts over 60 KB: ${own}`);

// The 3D maths, which needs no browser.
const { pose, project, mesh, sceneAt, flying, solidity } = await import("./scene.js");
const rect = { x: 700, y: 450, size: 480 };
for (const narrow of [false, true]) {
  const rest = pose(0, narrow);
  for (const [x, y] of [[-260, -260], [260, -260], [260, 260], [-260, 260]]) {
    const [px, py] = project([x, y, 0], rest, rect, 900);
    const off = Math.hypot(px - rect.x - (x / 520) * rect.size, py - rect.y - (y / 520) * rect.size);
    if (off > 0.5) fail(`pose 0: corner ${x},${y} is ${off.toFixed(2)} px off the canvas`);
  }
  // No jump anywhere, scene borders included.
  const values = (p) => [p.rx, p.rz, p.s * 100, ...p.lift, p.a * 100];
  for (let t = 0.001; t <= 7; t += 0.001) {
    const was = values(pose(t - 0.001, narrow));
    if (values(pose(t, narrow)).some((v, i) => Math.abs(v - was[i]) > 2)) { fail(`pose jumps at ${t.toFixed(3)}`); break; }
  }
  for (const border of [1, 2, 3, 4, 5, 6]) if (values(pose(border - 1e-7, narrow)).some((v, i) => Math.abs(v - values(pose(border + 1e-7, narrow))[i]) > 0.01)) fail(`pose jumps at scene ${border}`);
}
// The same scroll gives the same pose, whichever way it was reached.
const down = [0, 0.5, 1.5, 4.7, 6].map((t) => JSON.stringify(pose(t)));
const up = [6, 4.7, 1.5, 0.5, 0].map((t) => JSON.stringify(pose(t))).reverse();
if (down.join() !== up.join()) fail("scrolling back gives another pose");
// Where the flat canvas takes over, the wheel must be flat.
for (const t of [0, 0.12, 2, 5.97, 6]) if (solidity(pose(t)) !== 0 || flying(t)) fail(`not the flat canvas at ${t}`);
if (sceneAt(150, [0, 100, 200]) !== 1.5 || sceneAt(900, [0, 100, 200]) !== 2) fail("sceneAt counts wrongly");
const built = mesh(Array(10).fill("#f2b632"), "#1d1d1f", "#6f6f75");
if (built.data.some((v) => !Number.isFinite(v)) || built.shadow[0] + built.shadow[1] !== built.data.length / 9) fail("mesh is broken");

// Contrast (WCAG 2.2: 4.5 for text).
const lum = (h) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const c = facts.colors;
const pairs = [
  [c.text, c.hub], [c.text, c.disc], [c.sub, c.hub], [c.sub, c.disc], [c.sub, "#252528"], ["#c4c4ca", "#1d1d1f"], ["#c4c4ca", "#252528"],
  ...c.hues.map((h) => [h, c.disc]), [c.hub, c.hues[0]],
];
for (const [fg, bg] of pairs) if (ratio(fg, bg) < 4.5) fail(`contrast ${fg} on ${bg}: ${ratio(fg, bg).toFixed(2)}`);

if (hashOut() !== before) fail("the check changed site/out");

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("static checks passed");
