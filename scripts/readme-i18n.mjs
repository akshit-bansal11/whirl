// Fails when a docs/readme/README.<code>.md has drifted from the English README.md: the English
// changed since it was stamped, its headings, links, code blocks or pictures differ, or a
// language has no file. With no translation at all it passes.
//   node scripts/readme-i18n.mjs              checks (what CI runs)
//   node scripts/readme-i18n.mjs --stamp de   records that German was translated from today's English
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { posix } from "node:path";

const LANGUAGES = "ar de es fr hi it ja ko nl pl pt-BR ru tr zh-CN".split(" ");
const DIR = "docs/readme";
const STAMP = /<!-- source: sha256:([0-9a-f]+) -->\n*/;

const lf = (text) => text.replace(/\r\n/g, "\n");
/** What a translation must follow: no language bar, no comments. */
const content = (text) =>
  lf(text)
    .replace(/<!-- languages:start -->[\s\S]*?<!-- languages:end -->/g, "")
    .replace(/[ \t]*<!--[\s\S]*?-->/g, "")
    .trim();
const stamp = (english) => createHash("sha256").update(content(english)).digest("hex").slice(0, 12);

/** The parts of a README in `dir` that are the same in every language. */
function parts(text, dir) {
  const code = [];
  const prose = content(text).replace(/^ *(```+)[\s\S]*?^ *\1 *$/gm, (block) => {
    code.push(block.replace(/^ +/gm, ""));
    return "";
  });
  // An anchor is made from a translated heading, so only its presence counts.
  const target = (to) => {
    if (to.startsWith("#")) return "#";
    return /^[a-z]+:/i.test(to) ? to : posix.join(dir, to);
  };
  const found = (pattern) => [...prose.matchAll(pattern)].map((m) => target(m[1])).sort();
  return {
    headings: [...prose.matchAll(/^(#{1,6}) |<h([1-6])[ >]/gm)].map((m) => m[1]?.length ?? +m[2]),
    links: found(/(?:(?<!!)\[[^\]]*\]\(|<a [^>]*href=")([^)"\s]+)/g),
    pictures: found(/(?:!\[[^\]]*\]\(|<img [^>]*src="|<source [^>]*srcset=")([^)"\s]+)/g),
    "code blocks": code,
  };
}

/** What is wrong with one translation. */
function problems(english, translated) {
  const found = [];
  if (STAMP.exec(translated)?.[1] !== stamp(english)) {
    found.push("the English README changed since it was translated, or it has no stamp");
  }
  const want = parts(english, ".");
  const have = parts(translated, DIR);
  for (const key of Object.keys(want)) {
    if (JSON.stringify(want[key]) !== JSON.stringify(have[key])) found.push(`${key} differ`);
  }
  return found;
}

// The check checks itself, so that it is proven while no translation exists.
{
  const english =
    '# T\n\n<img src="assets/a.png">\n\n[g](docs/G.md) [w](https://x.test) [s](#a)\n\n```sh\nrun\n```\n';
  const good = `<!-- source: sha256:${stamp(english)} -->\n# U\n\n<img src="../../assets/a.png">\n\n[w](https://x.test) [h](../G.md) [s](#b)\n\n\`\`\`sh\nrun\n\`\`\`\n`;
  assert.deepEqual(problems(english, good), []);
  assert.deepEqual(problems(english.replace("# T", "# T <!-- check -->"), good), []);
  const bad = [
    [english.replace("# T", "# New"), good],
    [english, good.replace(STAMP, "")],
    [english, good.replace("# U", "## U")],
    [english, good.replace("# U", "U")],
    [english, good.replace("../G.md", "G.md")],
    [english, good.replace("[w](https://x.test) ", "")],
    [english, good.replace("a.png", "b.png")],
    [english, good.replace('<img src="../../assets/a.png">', "")],
    [english, good.replace("\nrun\n", "\nlauf\n")],
  ];
  for (const [source, translation] of bad) assert.ok(problems(source, translation).length > 0);
}

const english = lf(readFileSync("README.md", "utf8"));
const file = (code) => `${DIR}/README.${code}.md`;

const flag = process.argv.indexOf("--stamp");
if (flag !== -1) {
  const code = process.argv[flag + 1];
  assert.ok(LANGUAGES.includes(code), `--stamp needs one of: ${LANGUAGES.join(" ")}`);
  const text = lf(readFileSync(file(code), "utf8")).replace(STAMP, "");
  writeFileSync(file(code), `<!-- source: sha256:${stamp(english)} -->\n${text}`);
}

if (!LANGUAGES.some((code) => existsSync(file(code)))) {
  console.log("No translations yet: nothing to check.");
} else {
  const found = LANGUAGES.flatMap((code) =>
    existsSync(file(code))
      ? problems(english, lf(readFileSync(file(code), "utf8"))).map((p) => `${file(code)}: ${p}`)
      : [`${file(code)}: missing`],
  );
  for (const problem of found) console.log(`::error::${problem}`);
  if (found.length > 0) process.exit(1);
  console.log(`${LANGUAGES.length} translations match README.md.`);
}
