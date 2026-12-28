// One-off: records what the TypeScript wheel returns, for tests/replay.rs. Run by record.yml.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import * as g from "../../../src/wheel/geometry.ts";
import * as w from "../../../src/wheel/wheel-state.ts";

// The pure helpers of wheel.tsx, cut out of the source as they are.
const tsx = readFileSync("src/wheel/wheel.tsx", "utf8");
const cut = (from, to) => {
  const a = tsx.indexOf(from);
  const b = tsx.indexOf(to, a);
  if (a < 0 || b < 0) throw new Error(`wheel.tsx has no ${from}`);
  return tsx.slice(a, b);
};
writeFileSync(
  "src/wheel/recorded-helpers.ts",
  `import { hit } from "./geometry.ts";\nimport { current, shown, type State } from "./wheel-state.ts";\n` +
    cut("const clip", "type SectorProps") +
    cut("function hubLines", "export function Wheel") +
    "export { clip, hitAt, hubLines };\n",
);
const h = await import("../../../src/wheel/recorded-helpers.ts");

let seed = 0x5eed;
const below = (n) => {
  seed ^= seed << 13;
  seed ^= seed >>> 17;
  seed ^= seed << 5;
  return (seed >>> 0) % n;
};
const pick = (from) => from[below(from.length)];
const out = "crates/core/tests/fixtures/ts";
mkdirSync(out, { recursive: true });
const save = (name, rows) =>
  writeFileSync(`${out}/${name}.jsonl`, rows.map((r) => `${JSON.stringify(r)}\n`).join(""));

const hitName = (hit) => (hit.index === undefined ? hit.type : `${hit.type}${hit.index}`);
const hits = [];
for (let i = 0; i < 4000; i++) {
  const count = below(9);
  const ring = count && below(3) ? { slot: below(count), count: 1 + below(8) } : null;
  // Half anywhere, half on the circles where the answer changes.
  let [x, y] = [below(5300) / 10 - 5, below(5300) / 10 - 5];
  if (i % 2) {
    const r = pick([g.HUB, g.R, g.G, g.OUTER, g.OUTER + 30]) + (below(5) - 2) / 100;
    const t = (below(1440) / 4) * (Math.PI / 180);
    [x, y] = [260 + r * Math.sin(t), 260 - r * Math.cos(t)];
  }
  [x, y] = [Math.fround(x), Math.fround(y)];
  hits.push([String(x), String(y), count, ring?.slot ?? -1, ring?.count ?? 0, hitName(g.hit(x, y, count, ring))]);
}
save("hit", hits);

const arcs = [];
for (let count = 1; count <= 8; count++)
  for (let slot = 0; slot < count; slot++)
    for (let n = 1; n <= 12; n++) {
      const arc = g.childArc(slot, count, n);
      arcs.push([slot, count, n, String(arc.width), String(arc.start)]);
    }
save("child_arc", arcs);

// Every child sector the wheel can draw.
const spans = new Map();
for (let count = 1; count <= 8; count++)
  for (let slot = 0; slot < count; slot++)
    for (let n = 1; n <= 8; n++) {
      const arc = g.childArc(slot, count, n);
      for (let i = 0; i < n; i++) {
        const a0 = arc.start + (i - 0.5) * arc.width;
        const a1 = arc.start + (i + 0.5) * arc.width - (n > 1 ? 0 : 0.05);
        spans.set(`${a0} ${a1}`, [a0, a1]);
      }
    }
const labels = [];
const sectors = [];
for (const [a0, a1] of spans.values()) {
  const all = [];
  for (let chars = 1; chars <= g.LABEL_MAX; chars++) {
    const at = g.outerLabel(a0, a1, chars);
    all.push([at.x, at.iconY, at.textTop, at.textY, at.font].map(String).join(" "));
  }
  labels.push([String(a0), String(a1), all]);
  for (const [r0, r1, gap] of [[g.G, g.OUTER, 5], [g.HUB + 4, g.R, 1.5]]) {
    const path = g.sectorPath(r0, r1, a0, a1, gap);
    sectors.push([String(r0), String(r1), String(a0), String(a1), String(gap), path.body, path.rim]);
  }
}
save("outer_label", labels);
save("sector", sectors);

const words = ["Snip", "Notepad", "Calculator", "Windows Terminal", "ΟΔΟΣ", "İstanbul", "ẞig", "Éclair",
  "a b", "n1", "🎉 Party", "abcdefghi🎉jk", "Format 🎉", "日本語のとても長いラベルです", "", "Restart"];
const item = (depth = 0) => {
  const kind = below(depth ? 4 : 8);
  const children = !depth && (kind === 4 || kind === 5) ? Array.from({ length: below(5) }, () => item(1)) : null;
  const it = {
    label: pick(words), icon: "Circle", hold: kind === 1, lazy: !depth && kind === 6, children,
    defaultChild: children && below(2) ? below(5) : null,
  };
  if (below(5) === 0) it.detail = pick(["", "C:\\Program Files and more", "notes 🎉🎉🎉🎉🎉🎉🎉🎉", "Ω"]);
  return it;
};
const models = Array.from({ length: 40 }, (_, m) => ({
  session: 1,
  mode: m % 3 ? "hotkey" : "drag",
  title: pick(["Whirl", "Selected text", "A very long title 🎉🎉"]),
  waiting: m % 11 === 10,
  sets: m % 13 === 12 ? [] : Array.from({ length: 1 + below(3) }, (_, s) => ({
    id: m % 7 === 6 && s === 0 ? pick(["convert", "install"]) : `s${s}`,
    name: pick(["Everyday", "More", "A very long set name"]),
    slots: Array.from({ length: m % 5 ? 8 : 1 + below(8) }, () => (below(4) ? item() : null)),
  })),
  activeSet: below(8) === 0 ? below(4) : 0,
  note: m % 6 === 5 ? { text: "No", undo: below(2) === 0 } : null,
}));
save("models", models);

const ref = (r) => (r ? `${r.set}.${r.slot}.${r.child ?? "-"}` : "-");
const fnv = (text) => {
  let n = 0x811c9dc5;
  for (const byte of Buffer.from(text, "utf8")) n = Math.imul(n ^ byte, 0x01000193) >>> 0;
  return n;
};
const observe = (s, intent) => {
  const note = w.noteOf(s);
  const items = w.shown(s);
  const cur = w.current(s);
  const hub = h.hubLines(s);
  const said = s.model && !note ? (hub.detail ? `${hub.middle}, ${hub.detail}` : hub.middle) : "";
  const num = (v) => v ?? "-";
  return [
    s.set, num(s.on), num(s.ring), num(s.kid), s.query, ref(s.holding), s.dismissed, num(s.progress), s.dropped,
    intent.type, ref(intent.ref),
    items.map((e) => (e ? `${ref(e.ref)}=${h.clip(e.item.label, 10)}=${e.item.detail ? `${e.item.label}, ${e.item.detail}` : e.item.label}` : "-")).join(";"),
    ref(cur?.ref), note ? note.text : "-", w.expires(s),
    h.clip(hub.top, 14), h.clip(hub.middle, 11), hub.low, said,
    (s.model?.sets ?? []).map((set) => set.slots.map((i) => i?.children?.length ?? "-").join(",")).join(";"),
  ].join("|");
};

const keys = ["Escape", "Enter", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown",
  "Backspace", " ", "1", "2", "3", "5", "8", "9", "0", "n", "N", "o", "σ", "ς", "i", "é", "🎉", "a"];
const sequences = [];
let steps = 0;
for (let q = 0; q < 300; q++) {
  let state = w.initialState;
  const rows = [];
  for (let i = 0; i < 40; i++) {
    const kind = i === 0 && q % 10 ? 0 : below(20);
    const x = Math.fround(below(520));
    const y = Math.fround(below(520));
    const anyHit = () => {
      const type = pick(["hub", "slot", "slot", "slot", "child", "child", "outside", "none"]);
      return type === "slot" || type === "child" ? { type, index: below(9) } : { type };
    };
    let e;
    let code;
    const pointer = (type) => {
      const byPoint = below(3) > 0;
      const hit = byPoint ? h.hitAt(state, x, y) : anyHit();
      e = { type, hit };
      code = byPoint ? [type, x, y] : [type, hitName(hit)];
    };
    if (kind === 0 && below(i ? 4 : 1) === 0) {
      const m = below(models.length);
      e = { type: "model", model: models[m] };
      code = ["model", m];
    } else if (kind <= 2) pointer("hover");
    else if (kind <= 4) pointer("press");
    else if (kind === 5) pointer("drop");
    else if (kind === 6) {
      const slot = below(9);
      e = { type: "dwell", slot };
      code = ["dwell", slot];
    } else if (kind === 7) [e, code] = [{ type: "release" }, ["release"]];
    else if (kind === 8) {
      const key = pick(keys);
      [e, code] = [{ type: "keyup", key }, ["keyup", key]];
    } else if (kind === 9) {
      const delta = pick([-100, 0, 100]);
      [e, code] = [{ type: "spin", delta }, ["spin", delta]];
    } else if (kind === 10 && below(4) === 0) {
      const fraction = pick([0, 0.5, 1]);
      [e, code] = [{ type: "progress", fraction }, ["progress", fraction]];
    } else if (kind === 11) {
      const m = below(models.length);
      const items = models[m].sets[0]?.slots.flatMap((s) => (s ? [s] : [])).slice(0, below(4)) ?? [];
      // Mostly the open ring, so that a list changes under the highlight.
      const open = state.ring === null ? null : w.shown(state)[state.ring]?.ref;
      const at = open && below(4) ? open : { set: "s0", slot: below(8), child: null };
      const session = below(5) ? 1 : 2;
      e = { type: "children", session, ref: at, items };
      code = ["children", session, at.set, at.slot, m, items.length];
    } else if (kind === 12 && below(8) === 0) [e, code] = [{ type: "closed" }, ["closed"]];
    else if (kind === 12) [e, code] = [{ type: "expire" }, ["expire"]];
    else {
      const key = pick(keys);
      const repeat = below(8) === 0;
      [e, code] = [{ type: "key", key, repeat }, ["key", key, repeat]];
    }
    const next = w.step(state, e);
    state = next.state;
    rows.push([...code, fnv(observe(state, next.intent))]);
    steps++;
  }
  sequences.push(rows);
}
save("step", sequences);
console.log({ hit: hits.length, childArc: arcs.length, outerLabel: labels.length * g.LABEL_MAX, sector: sectors.length, sequences: sequences.length, steps });
