// Wheel units: a 520 x 520 square. Angles are degrees, 0 = up, clockwise.
export const SIZE = 520;
export const C = 260;
export const OUTER = 257;
export const R = 172.19;
export const HUB = 64.25;
export const G = 177.84;

/** One colour per slot position. contrast.test.ts checks each against slate. */
export const HUE = [
  "#f2b632",
  "#35c3cf",
  "#a98af5",
  "#7ac83c",
  "#2fbf9a",
  "#f0883c",
  "#f4655d",
  "#8b8df6",
];

export type Hit =
  | { type: "hub" }
  | { type: "slot"; index: number }
  | { type: "child"; index: number }
  | { type: "outside" }
  | { type: "none" };
export type Ring = { slot: number; count: number };

export function pt(r: number, deg: number): [number, number] {
  const t = ((deg - 90) * Math.PI) / 180;
  const round = (v: number) => Math.round(v * 10) / 10;
  return [round(C + r * Math.cos(t)), round(C + r * Math.sin(t))];
}

export function sectorPath(r0: number, r1: number, a0: number, a1: number, gap: number) {
  // Half the gap as an angle at radius r, so the gap keeps one width along the edge.
  const pad = (r: number) => ((gap / r) * 57.3) / 2;
  const big = a1 - a0 > 180 ? 1 : 0;
  const at = (r: number, deg: number) => pt(r, deg).join(",");
  const arc = (r: number, sweep: 0 | 1, to: string) => `A${r} ${r} 0 ${big} ${sweep} ${to}`;
  return {
    body: `M${at(r1, a0 + pad(r1))}${arc(r1, 1, at(r1, a1 - pad(r1)))}L${at(r0, a1 - pad(r0))}${arc(r0, 0, at(r0, a0 + pad(r0)))}Z`,
    rim: `M${at(r1 - 1, a0 + pad(r1))}${arc(r1 - 1, 1, at(r1 - 1, a1 - pad(r1)))}`,
  };
}

/** `start` is the centre angle of the first child. */
export function childArc(slot: number, slotCount: number, n: number) {
  const width = Math.min(36, 360 / n);
  return { width, start: (slot * 360) / slotCount - ((n - 1) / 2) * width };
}

export function hit(x: number, y: number, slotCount: number, ring: Ring | null): Hit {
  const dx = x - C;
  const dy = y - C;
  const r = Math.hypot(dx, dy);
  const a = ((Math.atan2(dy, dx) * 180) / Math.PI + 450) % 360;
  if (r < HUB) return { type: "hub" };
  if (r <= R && slotCount > 0) {
    const step = 360 / slotCount;
    return { type: "slot", index: Math.floor(((a + step / 2) % 360) / step) };
  }
  if (ring && r >= R && r <= OUTER + 30) {
    const { width, start } = childArc(ring.slot, slotCount, ring.count);
    const index = Math.floor(((((a - start + width / 2) % 360) + 360) % 360) / width);
    if (index < ring.count) return { type: "child", index };
  }
  return r > G ? { type: "outside" } : { type: "none" };
}

export const LABEL_MAX = 10;
export const ICON = 20;
/** The wheel font is monospaced: every character is this much of the font size wide. */
export const CHAR = 0.6;
const MARGIN = 3;
// Half the drawn gap between two children, plus the margin.
const SIDE = 2.5 + MARGIN;
const ICON_GAP = 4;
const FONTS = [13, 12, 11];
// Places to try, nearest to the middle of the slot first.
const OFFSETS = Array.from({ length: 41 * 41 }, (_, i) => ({
  dx: (i % 41) - 20,
  dy: Math.floor(i / 41) - 20,
})).sort((a, b) => a.dx ** 2 + a.dy ** 2 - (b.dx ** 2 + b.dy ** 2));

type Box = { left: number; top: number; right: number; bottom: number };

function inside({ left, top, right, bottom }: Box, a0: number, a1: number) {
  // The point of the box nearest the centre clears the inner edge.
  const near = Math.hypot(
    Math.min(Math.max(C, left), right) - C,
    Math.min(Math.max(C, top), bottom) - C,
  );
  if (near < G + MARGIN) return false;
  const corners = [
    [left, top],
    [right, top],
    [left, bottom],
    [right, bottom],
  ] as const;
  return corners.every(([x, y]) => {
    const dx = x - C;
    const dy = y - C;
    // Distance clockwise past the edge that starts at `deg`.
    const past = (deg: number) => {
      const t = (deg * Math.PI) / 180;
      return dx * Math.cos(t) + dy * Math.sin(t);
    };
    return Math.hypot(dx, dy) <= OUTER - MARGIN && past(a0) >= SIDE && past(a1) <= -SIDE;
  });
}

/**
 * Where an outer slot between `a0` and `a1` puts its icon and its label of `chars` characters, so
 * that both fit inside it. The font shrinks only when no place takes the larger one.
 */
export function outerLabel(a0: number, a1: number, chars: number) {
  const [px, py] = pt((G + OUTER) / 2, (a0 + a1) / 2);
  const place = (x: number, y: number, font: number) => {
    const top = y - (ICON + ICON_GAP + font) / 2;
    const textTop = top + ICON + ICON_GAP;
    return { x, iconY: top + ICON / 2, textTop, textY: textTop + font * 0.8, font };
  };
  for (const font of FONTS) {
    const half = (chars * CHAR * font) / 2;
    for (const { dx, dy } of OFFSETS) {
      const at = place(px + dx, py + dy, font);
      const text = {
        left: at.x - half,
        top: at.textTop,
        right: at.x + half,
        bottom: at.textTop + font,
      };
      const icon = {
        left: at.x - ICON / 2,
        top: at.iconY - ICON / 2,
        right: at.x + ICON / 2,
        bottom: at.iconY + ICON / 2,
      };
      if (inside(text, a0, a1) && inside(icon, a0, a1)) return at;
    }
  }
  return place(px, py, 11);
}
