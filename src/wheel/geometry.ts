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
