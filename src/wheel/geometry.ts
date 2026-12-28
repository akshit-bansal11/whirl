export const SIZE = 520;
export const C = 260;
export const OUTER = 257;
export const R = 172.19;
export const HUB = 64.25;
export const G = 177.84;

const round = (value: number) => Math.round(value * 10) / 10;

/** Point at radius `r` and angle `deg` (0 = up, clockwise) around the centre. */
export function pt(r: number, deg: number): [number, number] {
  const t = ((deg - 90) * Math.PI) / 180;
  return [round(C + r * Math.cos(t)), round(C + r * Math.sin(t))];
}

/** Ring sector between two radii and two angles, with a constant-width gap to its neighbours. */
export function sectorPath(r0: number, r1: number, a0: number, a1: number, gap: number) {
  const pad = (r: number) => ((gap / r) * 57.3) / 2;
  const big = a1 - a0 > 180 ? 1 : 0;
  const arc = (r: number, sweep: 0 | 1, to: number) => `A${r} ${r} 0 ${big} ${sweep} ${pt(r, to)}`;
  const outer = `M${pt(r1, a0 + pad(r1))}${arc(r1, 1, a1 - pad(r1))}`;
  const inner = `L${pt(r0, a1 - pad(r0))}${arc(r0, 0, a0 + pad(r0))}Z`;
  const rimStart = pt(r1 - 1, a0 + pad(r1));
  return {
    body: `${outer}${inner}`,
    rim: `M${rimStart}${arc(r1 - 1, 1, a1 - pad(r1))}`,
  };
}
