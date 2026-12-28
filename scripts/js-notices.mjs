// Writes THIRD-PARTY-NOTICES.txt from the cargo-about output, the installed JS packages and the
// texts in scripts/licences, then fails if anything in the bundle is not listed. Run in CI:
//   node scripts/js-notices.mjs <cargo-about output>
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const OUT = "THIRD-PARTY-NOTICES.txt";
const TARGET = "x86_64-pc-windows-msvc";
const CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index";
const OWN = new Set(["whirl", "whirl-core"]);
const RULE = "=".repeat(80);

const fail = (message) => {
  console.error(`notices: ${message}`);
  process.exit(1);
};
const read = (file) => fs.readFileSync(file, "utf8").replace(/\r\n/g, "\n").trim();
const run = (command) => execSync(command, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
const json = (command) => JSON.parse(run(command));
const vendored = (name) => read(path.join("scripts", "licences", name));
const section = (title, body) => `${RULE}\n${title}\n${RULE}\n\n${body}`;

// cargo-about leaves a marker where it found no file and would have to use a generic text.
// The real text comes from the crate's own files, or for a git crate from its repository root.
// Crates that publish no file at all have their repository's licence in scripts/licences.
const UNPACKAGED = {
  "alloc-stdlib": "alloc-no-stdlib.txt",
  "webview2-com": "webview2-rs.txt",
  "webview2-com-macros": "webview2-rs.txt",
  "webview2-com-sys": "webview2-rs.txt",
};
const licenceFiles = (dir) =>
  fs
    .readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^(licen[sc]e|copying|notice)/i.test(entry.name))
    .map((entry) => path.join(dir, entry.name))
    .sort();

const metadata = json(`cargo metadata --format-version 1 --locked --filter-platform ${TARGET}`);
function textsOf(id) {
  const [name, version] = id.split("@");
  const found = metadata.packages.find((p) => p.name === name && p.version === version);
  if (!found) fail(`${id} is not in cargo metadata`);
  const dir = path.dirname(found.manifest_path);
  let files = licenceFiles(dir);
  if (!files.length && found.source?.startsWith("git+")) {
    files = licenceFiles(path.join(dir, "..", ".."));
  }
  if (files.length) return files.map(read);
  if (Object.hasOwn(UNPACKAGED, name)) return [vendored(UNPACKAGED[name])];
  fail(`${id} has no licence text`);
}

const rust = read(process.argv[2] ?? fail("no cargo-about output given")).replace(
  /^@@NO-LICENCE-FILE@@ (.+)$/gm,
  (_, ids) => {
    // Crates that share a text are listed together above it.
    const owners = new Map();
    for (const id of ids.split(" ")) {
      for (const text of textsOf(id)) owners.set(text, [...(owners.get(text) ?? []), id]);
    }
    return [...owners].map(([text, who]) => `From ${who.join(", ")}:\n\n${text}`).join("\n\n");
  },
);

// JavaScript: follow production dependencies from package.json through node_modules.
const packages = new Map();
function visit(name, from) {
  let dir = from;
  while (!fs.existsSync(path.join(dir, "node_modules", name, "package.json"))) {
    if (path.dirname(dir) === dir) fail(`package ${name} is not installed`);
    dir = path.dirname(dir);
  }
  const root = fs.realpathSync(path.join(dir, "node_modules", name));
  const manifest = JSON.parse(read(path.join(root, "package.json")));
  const id = `${name}@${manifest.version}`;
  if (packages.has(id)) return;
  packages.set(id, { root, manifest });
  for (const dep of Object.keys(manifest.dependencies ?? {})) visit(dep, root);
}
for (const name of Object.keys(JSON.parse(read("package.json")).dependencies)) visit(name, ".");

const js = [...packages].sort().map(([id, { root, manifest }]) => {
  const files = fs.readdirSync(root).filter((file) => /^(licen[sc]e|copying|notice)/i.test(file));
  if (!files.length) fail(`${id} ships no licence file`);
  const texts = files.sort().map((file) => read(path.join(root, file)));
  // Lucide's ISC file names Feather's MIT licence without reproducing it.
  if (manifest.name === "lucide-react" && !texts.join().includes("Permission is hereby granted")) {
    texts.push(vendored("feather.txt"));
  }
  return section(`${id} (${manifest.license})`, texts.join("\n\n"));
});

// Flick: the themes compiled into launcher-core are ports, listed in the same checkout.
const launcher = metadata.packages.find((p) => p.name === "launcher-core");
if (!launcher) fail("launcher-core is not in cargo metadata");
const themes = read(
  path.join(path.dirname(launcher.manifest_path), "..", "..", "THIRD-PARTY-THEMES.md"),
);

// Rust: the crates really built for the target, as cargo itself sees them.
const tree = run(`cargo tree -p whirl --locked --target ${TARGET} -e normal --prefix none`);
const crates = new Set(
  tree
    .split("\n")
    .map((line) => /^(\S+) v(\S+)/.exec(line))
    .filter((match) => match && !OWN.has(match[1]))
    .map((match) => `${match[1]} ${match[2]}`),
);

// cargo's own tree can hold a crate that cargo-about pruned. List it here from its own files.
const listed = new Set(
  rust
    .split("\n")
    .map((line) => /^ {2}(\S+ \S+)/.exec(line)?.[1])
    .filter(Boolean),
);
const extra = [...crates]
  .filter((crate) => !listed.has(crate))
  .sort()
  .map((crate) => section(crate, textsOf(crate.replace(" ", "@")).join("\n\n")));
if (extra.length) console.log(`notices: ${extra.length} crates added from cargo tree`);

// MPL-2.0 section 3.2: say where the source is.
const mpl = metadata.packages
  .filter((p) => p.license?.includes("MPL-2.0") && crates.has(`${p.name} ${p.version}`))
  .map((p) => {
    // A patched or vendored crate has another source, and then "unmodified" would be untrue.
    if (p.source !== CRATES_IO) fail(`${p.name} ${p.version} is MPL-2.0 and not from crates.io`);
    return `  ${p.name} ${p.version}: https://crates.io/crates/${p.name}/${p.version}`;
  })
  .sort();

const out = [
  "Third-party notices for Whirl\n\nWhirl includes the software listed below, each under its own licence.",
  section(
    "Source code of the MPL-2.0 crates",
    `These are used unmodified, as published on crates.io. Their source is available at:\n\n${mpl.join("\n")}`,
  ),
  rust,
  ...extra,
  section("JavaScript packages", ""),
  ...js,
  section("Colour themes in Flick's launcher-core", `${themes}\n\n${vendored("vscode.txt")}`),
  section("WebView2 loader", vendored("webview2.txt")),
  section("Rust standard library", vendored("rust-std.txt")),
].join("\n\n");

// Coverage of the JS packages is checked against pnpm's own dependency list.
const bundled = new Set();
(function walk(dependencies = {}) {
  for (const [name, dep] of Object.entries(dependencies)) {
    bundled.add(`${name}@${dep.version}`);
    walk(dep.dependencies);
  }
})(json("pnpm list --prod --depth Infinity --json")[0].dependencies);
const missingPackages = [...bundled].filter((id) => !out.includes(`\n${id} (`));
if (missingPackages.length) {
  fail(`not listed: ${missingPackages.join(", ")}`);
}

fs.writeFileSync(OUT, `${out}\n`);
console.log(`notices: ${crates.size} crates, ${packages.size} JS packages, ${mpl.length} MPL-2.0`);
