// Joins template.html with i18n/<lang>.json and facts.json into out/. Node standard library only.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const read = (p) => readFileSync(dir + p, "utf8");
const facts = JSON.parse(read("facts.json"));
// On Vercel the address is the project's production one.
const host = process.env.VERCEL_PROJECT_PRODUCTION_URL;
if (host) facts.base = `https://${host}/`;
const base = facts.base;
const basePath = new URL(base).pathname;
const langs = readdirSync(dir + "i18n").filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5));
langs.sort((a, b) => (a === "en" ? -1 : b === "en" ? 1 : a.localeCompare(b)));

const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const json = (o) => JSON.stringify(o).replace(/</g, "\\u003c");
const get = (o, key) => key.split(".").reduce((v, k) => v?.[k], o);
const sha = (s) => `'sha256-${createHash("sha256").update(s).digest("base64")}'`;

// The app's own line icons, read from its library, in the normal weight.
const library = read("../crates/app/src/library_icons.rs");
function paths(name) {
  const found = library.match(new RegExp(`// ${name}\\n\\s*\\[([\\s\\S]*?)\\n\\s*\\],`));
  if (!found) throw new Error(`no icon "${name}" in the library`);
  const variants = [...found[1].matchAll(/\("([^"]*)",\s*&\[([^\]]*)\]\)/g)];
  const [, lines, fills] = variants[1] ?? variants[0];
  const filled = [...fills.matchAll(/"([^"]*)"/g)].map((m) => `<path fill="currentColor" fill-rule="evenodd" stroke="none" d="${m[1]}"/>`).join("");
  return `<path d="${lines}"/>${filled}`;
}
const icon = (name) => `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">${paths(name)}</svg>`;
// The app's drawing for each output of the list, by its first word: as the converter offers it.
const DRAWING = {
  jpg: "file-image", png: "image", webp: "globe", pdf: "docs", gif: "image-play", bmp: "grid-2x2", tiff: "layers", ico: "app-window",
  icns: "apple", jp2: "aperture", tga: "gamepad", qoi: "bolt", cbz: "book", resize: "resize", rotate: "rotate-screen", flip: "flip-horizontal",
  greyscale: "greyscale", compress: "compress", remove: "eraser", trim: "crop", join: "combine", docx: "file-type", txt: "align-left",
  html: "file-code", merge: "combine", split: "scissors", keep: "keep-pages", 2: "grid", mp4: "file-video", mp3: "file-music", mkv: "film",
  webm: "globe", mov: "clapperboard", m4a: "file-audio", wav: "sound-wave", avi: "video", sound: "headphones", for: "share",
  mute: "volume-mute", speed: "speedometer", pictures: "gallery", text: "captions", flac: "equalizer", ogg: "vinyl", opus: "broadcast",
  m4r: "bell", aac: "music", aiff: "waveform", mono: "mono", even: "volume-up", srt: "captions", vtt: "captions", ass: "captions",
  smi: "captions", lrc: "captions", ttml: "captions", documents: "docs", slides: "docs", data: "braces", format: "braces",
  sheets: "docs", xlsx: "file-spreadsheet", csv: "table", ods: "grid", tsv: "rows", json: "braces", extract: "folder-open",
  zip: "archive", "7z": "file-archive", tar: "package", "tar.gz": "box", "tar.xz": "boxes", "tar.zst": "container", pack: "package",
  "e-books": "docs", fonts: "text", "3d": "box", maps: "map", "vcf/ics": "contact", dxf: "shapes",
};
// Where one format is drawn otherwise for another kind of file.
const IN_GROUP = {
  video: { webp: "file-image" },
  subtitles: { vtt: "globe", ass: "palette", txt: "docs", smi: "message-square", lrc: "music", ttml: "file-code" },
  sheets: { format: "indent" },
  ebooks: { fonts: "text", woff: "globe" },
};
const drawing = (group, label) => {
  const word = label.toLowerCase().split(" ")[0];
  return IN_GROUP[group]?.[word] ?? DRAWING[word] ?? "file";
};
const ICONS = ["image", "docs", "video", "music", "captions", "file", "files", "table", "archive", "book", "box", "pencil-sparkle", "grid-list", "apps", "layers", "text", "expand", "link"];
const GROUPS = { pictures: "image", pdf: "docs", video: "video", audio: "music", subtitles: "captions", docs: "file", sheets: "table", archives: "archive", ebooks: "book", more: "box" };

// The newest published release, or null. Never a made-up version.
function release() {
  const path = process.env.RELEASE_JSON;
  if (!path || !existsSync(path)) return null;
  let r;
  try { r = JSON.parse(readFileSync(path, "utf8")); } catch { return null; }
  if (!r?.tag_name || r.draft || r.prerelease) return null;
  const exe = r.assets?.find((a) => a.name.endsWith(".exe"));
  if (!exe?.browser_download_url.startsWith(facts.repo + "/releases/download/")) return null;
  return {
    version: r.tag_name.replace(/^v/, ""),
    name: exe.name,
    url: exe.browser_download_url,
    size: `${(exe.size / 1e6).toFixed(1)} MB`,
    sha: exe.digest?.startsWith("sha256:") ? exe.digest.slice(7) : null,
  };
}

// Another folder may be given, so that check.mjs can try a build without touching out/.
const out = process.argv[2] ? resolve(process.argv[2]) + "/" : dir + "out/";
rmSync(out, { recursive: true, force: true });
mkdirSync(out + "img", { recursive: true });

const css = read("style.css").replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s+/gm, "");
// The scripts have no multi-line strings, so trimming lines is safe.
for (const name of ["app.js", "ui.js", "track.js", "wheel.js"]) {
  writeFileSync(out + name, read(name).split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("//")).join("\n") + "\n");
}
// The real wheel: scripts/site/wasm.sh builds it before this runs.
if (!existsSync(dir + ".wasm/wheel.wasm")) throw new Error("no site/.wasm/wheel.wasm: run scripts/site/wasm.sh first");
cpSync(dir + ".wasm/wheel.wasm", out + "wheel.wasm");
cpSync(dir + ".wasm/wheel.png", out + "img/wheel.png");
cpSync(dir + ".wasm/floor", out + "img/floor", { recursive: true });
cpSync(dir + "fonts", out + "fonts", { recursive: true });
const favicon = readFileSync(dir + "../assets/brand/whirl/icon.svg", "utf8");
writeFileSync(out + "favicon.svg", favicon);
for (const img of ["settings.png", "settings-narrow.png", "social.png", "apple-touch-icon.png"]) if (existsSync(dir + "img/" + img)) cpSync(dir + "img/" + img, out + "img/" + img);

// A PNG holds its width and height at bytes 16 and 20. Read from the file, so never declared wrong.
const social = existsSync(dir + "img/social.png") ? readFileSync(dir + "img/social.png") : null;
const ogSize = social ? `<meta property="og:image:width" content="${social.readUInt32BE(16)}">\n  ` +
  `<meta property="og:image:height" content="${social.readUInt32BE(20)}">` : "";
const touchIcon = existsSync(dir + "img/apple-touch-icon.png");

// The one address search engines are told, wherever this build is served.
const url = (lang) => facts.canonical + (lang === "en" ? "" : lang + "/");
const rel = release();
// The host's build has asked GitHub: no release here is a wrong answer, not news.
if (process.env.VERCEL && !rel) throw new Error("no release in GitHub's answer");

for (const lang of langs) {
  const text = JSON.parse(read(`i18n/${lang}.json`));
  const L = (key) => {
    const v = get(text, key);
    if (typeof v !== "string") throw new Error(`${lang}: missing text key "${key}"`);
    return v;
  };
  const prefix = lang === "en" ? "./" : "../";
  const facts2 = rel
    ? [[L("release.versionPrefix"), rel.version], [L("release.sizePrefix"), rel.size]]
    : [];
  const arrow = `<span class="arrow" aria-hidden="true">&rarr;</span>`;
  const metaHtml = rel
    ? `<div class="release-facts">${facts2.map(([k, v]) => `<span>${esc(k)} ${esc(v)}</span>`).join("")}</div>`
    : `<div>${esc(L("release.notOutYet"))}</div>`;
  // Beside the step that checks it.
  const shaHtml = rel
    ? `<div class="release-sha">${rel.sha ? `${esc(L("release.shaPrefix"))} <code class="mono">${rel.sha}</code>` : esc(L("release.shaFallback"))}</div>`
    : "";
  const jsonLd = json({
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: L("meta.appName"),
    description: L("meta.description"),
    operatingSystem: L("meta.operatingSystem"),
    applicationCategory: L("meta.category"),
    url: url(lang),
    license: facts.licenseUrl,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    ...(rel ? { softwareVersion: rel.version, downloadUrl: rel.url } : {}),
  });
  // The style names its fonts and grain from where the page is, so each place has its own hash.
  const styled = (root) => {
    const sheet = css.replaceAll("__ROOT__", root);
    return { "build.css": sheet, "build.csp": csp(sheet) };
  };
  const csp = (sheet) =>
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src ${sha(sheet)}; img-src 'self'; connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'">`;
  // Both lengths are written; the style shows the short one on a phone's first step.
  const both = (long, short) => `<span class="long">${esc(long)}</span><span class="short">${esc(short)}</span>`;
  // The first opening after a start is said in the name, so that the figure stays on one line.
  const openLabel = L("light.openTimeLabel").replace("{first}", facts.metrics.openTime.first);
  const vars = {
    "build.lang": lang,
    ...styled(prefix),
    "build.jsonLd": jsonLd,
    "build.canonical": url(lang),
    "build.hreflangs": langs.map((l) => `<link rel="alternate" hreflang="${l}" href="${url(l)}">`).join("") +
      `<link rel="alternate" hreflang="x-default" href="${url("en")}">`,
    "build.prefix": prefix,
    "build.ogSize": ogSize,
    "build.touchIcon": touchIcon ? `<link rel="apple-touch-icon" href="${prefix}img/apple-touch-icon.png">` : "",
    "build.langSwitcher": langs.length < 2 ? "" : `<span class="lang-nav" role="group" aria-label="${esc(L("meta.langSwitchLabel"))}">` +
      langs.map((l) => `<a class="nav-link" lang="${l}" href="${prefix}${l === "en" ? "" : l + "/"}">${l.toUpperCase()}</a>`).join("") + "</span>",
    "build.i18nJson": json(text.app),
    // Before the first release there is nothing to download: one button, to the repository.
    "release.actions": (rel ? `<a class="btn btn-primary" href="${esc(rel.url)}" aria-label="${esc(L("release.downloadBtn"))}">${both(L("release.downloadBtn"), L("release.downloadShort"))}${arrow}</a>` : "") +
      `<a class="btn${rel ? "" : " btn-primary"}" href="${esc(facts.repo)}" aria-label="${esc(L("hero.viewGithub"))}">${both(L("hero.viewGithub"), L("hero.githubShort"))}</a>`,
    // The header's is short to the eye; its accessible name is the whole one.
    "release.headerAction": rel
      ? `<a class="btn btn-primary" href="${esc(rel.url)}" aria-label="${esc(L("release.downloadBtn"))}">${esc(L("release.downloadShort"))}</a>`
      : `<a class="btn btn-primary" href="${esc(facts.repo)}">${esc(L("hero.viewGithub"))}</a>`,
    "release.panelAction": `<a class="btn btn-primary" href="${esc(rel ? rel.url : facts.repo)}">${esc(L(rel ? "release.downloadBtn" : "hero.viewGithub"))}</a>`,
    "release.metaHtml": metaHtml,
    "light.openTimeLabel": esc(openLabel),
    "release.shaHtml": shaHtml,
    "release.installerName": esc(rel ? rel.name : L("release.installerGeneric")),
  };
  for (const name of ICONS) vars[`icon.${name}`] = icon(name);
  const drawings = new Map();
  for (const [group, name] of Object.entries(GROUPS)) {
    vars[`groupicon.${group}`] = icon(name);
    for (const side of ["inputs", "outputs"]) {
      // Split at commas and semicolons that are not inside brackets.
      vars[`plates.${group}.${side}`] = L(`converts.groups.${group}.${side}`).split(/[,;](?![^()]*\))/).map((s, i) => {
        const label = s.trim();
        if (side === "inputs") return `<li>${esc(label)}</li>`;
        // The drawing the wheel gives the format. The app has no fixed hue for one (a hue goes by the
        // place on the wheel), so the places of this list are counted the same way.
        const drawn = drawing(group, label);
        drawings.set(drawn, `<symbol id="o-${drawn}" viewBox="0 0 24 24">${paths(drawn)}</symbol>`);
        return `<li class="place-${i % 10}" data-icon="o-${drawn}">${esc(label)}</li>`;
      }).join("");
    }
  }
  // The drawings of the outputs, fetched when the page has loaded: they are not of the first view.
  writeFileSync(out + "icons.svg", `<svg xmlns="http://www.w3.org/2000/svg">${[...drawings.values()].join("")}</svg>\n`);
  const fill = (tpl) => tpl.replace(/\{\{([\w.-]+)\}\}/g, (_, key) => {
    if (key in vars) return vars[key];
    if (key.startsWith("facts.")) return esc(get(facts, key.slice(6)));
    return esc(L(key));
  });

  const target = out + (lang === "en" ? "" : lang + "/");
  mkdirSync(target, { recursive: true });
  writeFileSync(target + "index.html", fill(read("template.html")));

  if (lang !== "en") continue;
  // The 404 page is served at any depth, so its links start at the base path.
  Object.assign(vars, styled(basePath));
  writeFileSync(out + "404.html", fill(read("404.template.html")).replace(/href="\.\//g, `href="${basePath}`));
  writeFileSync(out + "robots.txt", `User-agent: *\nAllow: /\nSitemap: ${facts.canonical}sitemap.xml\n`);
  writeFileSync(out + "sitemap.xml",
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n` +
    langs.map((l) => `  <url><loc>${url(l)}</loc></url>\n`).join("") + "</urlset>\n");
  const m = facts.metrics;
  writeFileSync(out + "llms.txt", [
    `# ${L("meta.appName")}`, `> ${L("llms.summary")}`,
    `## ${L("llms.sectionWheel")}`, L("llms.sectionWheelBody"),
    `## ${L("llms.sectionConvert")}`, L("llms.sectionConvertBody"),
    `## ${L("llms.sectionNumbers")}`,
    [["installerLabel", m.installer], ["installedLabel", m.installed], ["memoryLabel", m.memory], ["openTimeLabel", m.openTime]]
      .map(([k, v]) => `- ${L("light." + k).replace("{first}", v.first)}: ${v.value}`).join("\n"),
    `${L("light.measuredPrefix")} ${m.commit}${L("light.measuredSuffix")}`,
    `## ${L("llms.sectionPrivacy")}`, `${L("private.lead")} ${L("private.item4Body")}`,
    `## ${L("llms.sectionInstall")}`, `${L("install.lead")} ${L("install.step3Body")}`,
    `## ${L("llms.sectionLinks")}`, `- ${facts.repo}\n- ${facts.releasesUrl}`,
  ].join("\n\n") + "\n");

  // The social picture. CI turns it into social.png with the runner's Chrome.
  const h = facts.colors.hues;
  const words = L("hero.h1").split(" ");
  const lines = [""];
  for (const w of words) {
    if ((lines.at(-1) + " " + w).trim().length > 16) lines.push(w);
    else lines[lines.length - 1] = (lines.at(-1) + " " + w).trim();
  }
  writeFileSync(out + "social.svg",
    `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630" font-family="'Segoe UI Variable','Segoe UI',system-ui,sans-serif">` +
    `<rect width="1200" height="630" fill="${facts.colors.ground}"/>` +
    `<text x="80" y="150" font-size="44" font-weight="600" fill="${h[0]}">${esc(L("meta.appName"))}</text>` +
    lines.map((t, i) => `<text x="80" y="${270 + i * 84}" font-size="68" font-weight="600" fill="${facts.colors.text}">${esc(t)}</text>`).join("") +
    favicon.replace("<svg ", `<svg x="660" y="85" width="460" height="460" `).replace(/<title>.*?<\/title>/, "") +
    "</svg>\n");

  // The home screen icon, on an opaque ground. CI turns it into apple-touch-icon.png.
  writeFileSync(out + "touch.svg",
    `<svg xmlns="http://www.w3.org/2000/svg" width="180" height="180" viewBox="0 0 512 512">` +
    `<rect width="512" height="512" fill="${facts.colors.ground}"/>` +
    favicon.replace("<svg ", `<svg width="512" height="512" `).replace(/<title>.*?<\/title>/, "") +
    "</svg>\n");
}
console.log(`built ${langs.join(", ")}; release: ${rel ? rel.version : "none"}`);
