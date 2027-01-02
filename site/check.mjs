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
const sources = ["template.html", "404.template.html", "app.js", "ui.js", "track.js", "build.mjs"].map((p) => [p, read(p)]);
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
  ...[...all.matchAll(/\{\{([\w.-]+)\}\}/g)].map((m) => m[1]).filter((k) => !/^(build|facts|release|icon|groupicon|plates)\./.test(k)),
  ...[...all.matchAll(/\bL\(([^()]*(?:\([^()]*\))?[^()]*)\)/g)].flatMap((m) => [...m[1].matchAll(/"([a-z]+\.[\w.]+)"/gi)].map((x) => x[1])),
  ...[...(read("app.js") + read("ui.js")).matchAll(/"(ui\.\w+)"/g)].map((m) => "app." + m[1]),
  // build.mjs picks these four by name.
  ...["installer", "installed", "memory", "openTime"].map((k) => `light.${k}Label`),
]);
const en = leaves(JSON.parse(read("i18n/en.json")));
for (const k of en) if (k.startsWith("converts.groups.")) used.add(k);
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
  const bare = src.replace(/<!--[\s\S]*?-->/g, "").replace(/<(style|script)\b[\s\S]*?<\/\1>/g, "").replace(/\{\{[\w.-]+\}\}/g, "");
  for (const m of bare.matchAll(/>([^<>]*\p{L}[^<>]*)</gu)) fail(`${name}: hard-coded text "${m[1].trim()}"`);
  for (const m of src.matchAll(/\s(aria-label|alt|title|placeholder)="(?!\{\{)([^"]+)"/g)) fail(`${name}: hard-coded ${m[1]} "${m[2]}"`);
}
for (const name of ["app.js", "ui.js", "track.js"]) for (const m of read(name).matchAll(/(textContent|placeholder|title|ariaLabel)\s*=\s*(["'`])[^"'`]*\p{L}[^"'`]*\2/gu)) fail(`${name}: hard-coded text: ${m[0]}`);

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

const index = read("out/index.html");
const scenes = [...index.matchAll(/data-scene="(\w+)"/g)].map((m) => m[1]).join(" ");
if (scenes !== "track formats settings light private install questions") fail(`scenes: ${scenes}`);

// Budgets. The first view is what is loaded before the wheel's own program (wheel.wasm) and the
// floor's pictures, which come after the first paint.
const size = (p) => statSync(dir + "out/" + p).size;
const scripts = readdirSync(dir + "out").filter((p) => p.endsWith(".js"));
for (const p of ["app.js", "ui.js", "track.js", "wheel.js"]) if (!scripts.includes(p)) fail(`not built: ${p}`);
const own = scripts.reduce((n, p) => n + size(p), 0);
const fontBytes = size("fonts/Geist-latin.woff2") + size("fonts/GeistMono-latin.woff2");
const first = size("index.html") + size("favicon.svg") + fontBytes + own + size("img/wheel.png");
console.log(`first view ${first} bytes, scripts ${own} bytes, text strings ${en.length}`);
if (first > 200 * 1024) fail(`first view over 200 KB: ${first}`);
if (own > 45 * 1024) fail(`scripts over 45 KB: ${own}`);

// The only colours on the page are the app's. Black with alpha is for masks and shadows.
const c = facts.colors;
const tokens = [c.ground, c.panel, "#26262a", "#2c2c31", "#303035", "#3a3a41", c.text, c.sub, "#f0b429", ...c.hues];
const allowed = new Set([...tokens, "#000", "#0000", "#00000073", "#000000db", "#00000047"]);
for (const name of ["style.css", "template.html"]) {
  const src = read(name).replace(/\/\*[\s\S]*?\*\//g, "");
  for (const [colour] of src.matchAll(/#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})\b(?![\w-])|\b(?:rgba?|hsla?|oklch|oklab)\([^)]*\)/gi)) {
    if (!allowed.has(colour.toLowerCase())) fail(`${name}: colour outside the list: ${colour}`);
  }
}
const style = read("style.css");
for (const [token, value] of [["ground", c.ground], ["panel", c.panel], ["text", c.text], ["sub", c.sub]]) {
  if (!style.includes(`--${token}: ${value};`)) fail(`style.css: --${token} is not ${value}`);
}

// Contrast (WCAG 2.2: 4.5 for text), on the grounds and on a third of each hue.
const lum = (h) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const third = (hue) => "#" + [1, 3, 5].map((i) => Math.round(0.33 * parseInt(hue.slice(i, i + 2), 16) + 0.67 * parseInt(c.panel.slice(i, i + 2), 16)).toString(16).padStart(2, "0")).join("");
const pairs = [
  [c.text, c.ground], [c.text, c.panel], [c.sub, c.ground], [c.sub, c.panel], [c.sub, "#26262a"], [c.ground, c.text],
  ...c.hues.map((h) => [c.text, third(h)]),
];
for (const [fg, bg] of pairs) if (ratio(fg, bg) < 4.5) fail(`contrast ${fg} on ${bg}: ${ratio(fg, bg).toFixed(2)}`);

if (hashOut() !== before) fail("the check changed site/out");

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("static checks passed");
