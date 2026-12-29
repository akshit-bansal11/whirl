// Joins template.html with i18n/<lang>.json and facts.json into out/. Node standard library only.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const read = (p) => readFileSync(dir + p, "utf8");
const facts = JSON.parse(read("facts.json"));
const base = facts.base;
const basePath = new URL(base).pathname;
const langs = readdirSync(dir + "i18n").filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5));
langs.sort((a, b) => (a === "en" ? -1 : b === "en" ? 1 : a.localeCompare(b)));

const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const json = (o) => JSON.stringify(o).replace(/</g, "\\u003c");
const get = (o, key) => key.split(".").reduce((v, k) => v?.[k], o);
const sha = (s) => `'sha256-${createHash("sha256").update(s).digest("base64")}'`;

// color-mix(in oklab, hue 42%, disc), as the app fills a selected sector.
function mix(hue, disc) {
  const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const enc = (c) => {
    c = Math.min(1, Math.max(0, c));
    return c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055;
  };
  const lab = (hex) => {
    const [r, g, b] = [1, 3, 5].map((i) => lin(parseInt(hex.slice(i, i + 2), 16) / 255));
    const l = Math.cbrt(0.41222146 * r + 0.53633255 * g + 0.051445995 * b);
    const m = Math.cbrt(0.2119035 * r + 0.6806995 * g + 0.10739696 * b);
    const s = Math.cbrt(0.08830246 * r + 0.28171885 * g + 0.6299787 * b);
    return [
      0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
      1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
      0.025904037 * l + 0.78277177 * m - 0.80867577 * s,
    ];
  };
  const h = lab(hue), d = lab(disc);
  const [L, a, b] = [0, 1, 2].map((i) => h[i] * 0.42 + d[i] * 0.58);
  const l = (L + 0.39633778 * a + 0.21580376 * b) ** 3;
  const m = (L - 0.105561346 * a - 0.06385417 * b) ** 3;
  const s = (L - 0.08948418 * a - 1.2914855 * b) ** 3;
  return "#" + [
    4.0767417 * l - 3.3077116 * m + 0.23096994 * s,
    -1.268438 * l + 2.6097574 * m - 0.34131938 * s,
    -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s,
  ].map((c) => Math.round(enc(c) * 255).toString(16).padStart(2, "0")).join("");
}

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
    size: `${(exe.size / 1048576).toFixed(1)} MB`,
    sha: exe.digest?.startsWith("sha256:") ? exe.digest.slice(7) : null,
  };
}

const data = {
  geometry: facts.geometry,
  colors: facts.colors,
  selectedHues: facts.colors.hues.map((h) => mix(h, facts.colors.disc)),
  timing: facts.timing,
  defaultSets: facts.defaultSets,
  convertPresets: facts.convertPresets,
  icons: facts.icons,
};

// The wheel in the settings drawing: the first default set, with the app's geometry and icons.
function editorWheel(L) {
  const { c, r, hub, icon } = facts.geometry;
  const at = (rad, deg) => [c + rad * Math.sin((deg * Math.PI) / 180), c - rad * Math.cos((deg * Math.PI) / 180)].map((v) => v.toFixed(1)).join(" ");
  const shape = ([kind, a, b, w, h, rx]) =>
    kind === "p" ? `<path d="${a}"/>` : kind === "c" ? `<circle cx="${a}" cy="${b}" r="${w}"/>` : `<rect x="${a}" y="${b}" width="${w}" height="${h}" rx="${rx}"/>`;
  const slots = facts.defaultSets[0].slots.map((slot, i) => {
    const hue = facts.colors.hues[i], mid = i * 45, from = mid - 22, to = mid + 22;
    const rim = `M ${at(r, from)} A ${r} ${r} 0 0 1 ${at(r, to)}`;
    const [x, y] = at((hub + r) / 2 + 6, mid).split(" ").map(Number);
    const ink = i === 0 ? facts.colors.text : hue;
    return `<path d="${rim} L ${at(hub + 4, to)} A ${hub + 4} ${hub + 4} 0 0 0 ${at(hub + 4, from)} Z" fill="${i === 0 ? data.selectedHues[0] : facts.colors.disc}"/>` +
      `<path d="${rim}" fill="none" stroke="${hue}" stroke-width="${i === 0 ? 5 : 2}"/>` +
      `<g transform="translate(${x - 12} ${y - 22})" fill="none" stroke="${ink}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${(facts.icons[slot.icon] ?? []).map(shape).join("")}</g>` +
      `<text x="${x}" y="${y + icon - 2}" fill="${ink}" font-size="17" text-anchor="middle">${esc(L(slot.labelKey))}</text>`;
  }).join("");
  return `<g transform="translate(468 327) scale(1.14) translate(${-c} ${-c})"><circle cx="${c}" cy="${c}" r="${r}" fill="${facts.colors.disc}"/>${slots}` +
    `<circle cx="${c}" cy="${c}" r="${hub}" fill="${facts.colors.hub}" stroke="#3a3a3e"/>` +
    `<text x="${c}" y="${c - 8}" fill="${facts.colors.sub}" font-size="17" text-anchor="middle">${esc(L("settingsDraw.hubTitle"))}</text>` +
    `<text x="${c}" y="${c + 16}" fill="${facts.colors.text}" font-size="20" font-weight="600" text-anchor="middle">${esc(L("settingsDraw.hubItem"))}</text></g>`;
}

const out = dir + "out/";
rmSync(out, { recursive: true, force: true });
mkdirSync(out + "img", { recursive: true });

const css = read("style.css").replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s+/gm, "");
// app.js has no multi-line strings, so trimming lines is safe.
const script = read("app.js").split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("//")).join("\n") + "\n";
writeFileSync(out + "app.js", script);
const favicon = readFileSync(dir + "../assets/brand/whirl/icon.svg", "utf8");
writeFileSync(out + "favicon.svg", favicon);
for (const img of ["settings.png", "social.png"]) if (existsSync(dir + "img/" + img)) cpSync(dir + "img/" + img, out + "img/" + img);

const url = (lang) => base + (lang === "en" ? "" : lang + "/");
const rel = release();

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
  const metaHtml = rel
    ? `<div class="release-facts">${facts2.map(([k, v]) => `<span>${esc(k)} ${esc(v)}</span>`).join("")}</div>` +
      `<div class="release-sha">${rel.sha ? `${esc(L("release.shaPrefix"))} <code class="mono">${rel.sha}</code>` : esc(L("release.shaFallback"))}</div>`
    : `<div>${esc(L("release.notOutYet"))}</div>`;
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
  const csp = () =>
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self'; style-src ${sha(css)}; img-src 'self'; base-uri 'none'; form-action 'none'">`;
  const vars = {
    "build.lang": lang,
    "build.csp": csp(),
    "build.css": css,
    "build.jsonLd": jsonLd,
    "build.canonical": url(lang),
    "build.hreflangs": langs.map((l) => `<link rel="alternate" hreflang="${l}" href="${url(l)}">`).join("") +
      `<link rel="alternate" hreflang="x-default" href="${url("en")}">`,
    "build.prefix": prefix,
    "build.langSwitcher": langs.length < 2 ? "" : `<span class="lang-nav" role="group" aria-label="${esc(L("meta.langSwitchLabel"))}">` +
      langs.map((l) => `<a class="nav-link" lang="${l}" href="${prefix}${l === "en" ? "" : l + "/"}">${l.toUpperCase()}</a>`).join("") + "</span>",
    "build.i18nJson": json(text.app),
    "build.dataJson": json(data),
    "build.editorWheel": editorWheel(L),
    "release.url": rel ? rel.url : facts.releasesUrl,
    "release.cta": esc(L(rel ? "release.downloadBtn" : "release.getOnGithub")),
    "release.metaHtml": metaHtml,
    "release.installerName": esc(rel ? rel.name : L("release.installerGeneric")),
  };
  const fill = (tpl) => tpl.replace(/\{\{([\w.]+)\}\}/g, (_, key) => {
    if (key in vars) return vars[key];
    if (key.startsWith("facts.")) return esc(get(facts, key.slice(6)));
    return esc(L(key));
  });

  let template = read("template.html");
  if (existsSync(out + "img/settings.png")) {
    template = template.replace(
      /<!--SETTINGS_PREVIEW_START-->[\s\S]*<!--SETTINGS_PREVIEW_END-->/,
      `<img class="settings-shot" src="{{build.prefix}}img/settings.png" alt="{{customize.previewAlt}}" loading="lazy">`,
    );
  }
  const target = out + (lang === "en" ? "" : lang + "/");
  mkdirSync(target, { recursive: true });
  writeFileSync(target + "index.html", fill(template));

  if (lang !== "en") continue;
  // The 404 page is served at any depth, so its links start at the base path.
  writeFileSync(out + "404.html", fill(read("404.template.html")).replace(/href="\.\//g, `href="${basePath}`));
  writeFileSync(out + "robots.txt", `User-agent: *\nAllow: /\nSitemap: ${base}sitemap.xml\n`);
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
      .map(([k, v]) => `- ${L("light." + k)}: ${v.value}`).join("\n"),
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
    `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="640" viewBox="0 0 1280 640" font-family="'Segoe UI Variable','Segoe UI',system-ui,sans-serif">` +
    `<rect width="1280" height="640" fill="${facts.colors.hub}"/>` +
    `<text x="80" y="150" font-size="44" font-weight="600" fill="${h[0]}">${esc(L("meta.appName"))}</text>` +
    lines.map((t, i) => `<text x="80" y="${270 + i * 84}" font-size="68" font-weight="600" fill="${facts.colors.text}">${esc(t)}</text>`).join("") +
    favicon.replace("<svg ", `<svg x="740" y="90" width="460" height="460" `).replace(/<title>.*?<\/title>/, "") +
    "</svg>\n");
}
console.log(`built ${langs.join(", ")}; release: ${rel ? rel.version : "none"}`);
