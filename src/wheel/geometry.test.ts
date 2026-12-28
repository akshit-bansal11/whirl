import { describe, expect, it } from "vitest";
import {
  C,
  CHAR,
  childArc,
  G,
  hit,
  ICON,
  LABEL_MAX,
  OUTER,
  outerLabel,
  pt,
  sectorPath,
} from "./geometry";

describe("geometry", () => {
  it("measures angles clockwise from up", () => {
    expect(pt(100, 0)).toEqual([260, 160]);
    expect(pt(100, 90)).toEqual([360, 260]);
  });

  it("draws a closed sector", () => {
    const { body } = sectorPath(68, 172, -22.5, 22.5, 1.5);
    expect(body.startsWith("M")).toBe(true);
    expect(body.endsWith("Z")).toBe(true);
  });

  it("centres a child arc on its slot", () => {
    expect(childArc(0, 8, 3)).toEqual({ width: 36, start: -36 });
    expect(childArc(2, 8, 1)).toEqual({ width: 36, start: 90 });
    expect(childArc(0, 8, 12).width).toBe(30);
  });

  it.each([
    [260, 260, null, { type: "hub" }],
    [260, 140, null, { type: "slot", index: 0 }],
    [380, 260, null, { type: "slot", index: 2 }],
    [260, 40, { slot: 0, count: 3 }, { type: "child", index: 1 }],
    [260, 40, null, { type: "outside" }],
    [260, 84, null, { type: "none" }],
  ])("hits (%i, %i) with ring %o", (x, y, ring, expected) => {
    expect(hit(x, y, 8, ring)).toEqual(expected);
  });

  it("fits every outer label and icon inside its slot", () => {
    const bad: string[] = [];
    // Samples along the edges of a box, each checked in polar terms with a margin of 3.
    const fits = (x: number, y: number, w: number, h: number, mid: number, half: number) =>
      [0, 0.25, 0.5, 0.75, 1].every((i) =>
        [0, 0.5, 1].every((j) => {
          const dx = x - w / 2 + w * i - C;
          const dy = y + h * j - C;
          const r = Math.hypot(dx, dy);
          const a = (Math.atan2(dx, -dy) * 180) / Math.PI;
          const off = Math.abs(((a - mid + 540) % 360) - 180);
          // 2.5 is half the drawn gap between two children.
          const edge = r * Math.sin(((half - off) * Math.PI) / 180) - 2.5;
          return r >= G + 3 && r <= OUTER - 3 && edge >= 3;
        }),
      );
    for (let slots = 1; slots <= 8; slots++) {
      for (let slot = 0; slot < slots; slot++) {
        for (let n = 1; n <= 8; n++) {
          const arc = childArc(slot, slots, n);
          for (let i = 0; i < n; i++) {
            const mid = arc.start + i * arc.width;
            for (let chars = 1; chars <= LABEL_MAX; chars++) {
              const half = arc.width / 2;
              const at = outerLabel(mid - half, mid + half - (n > 1 ? 0 : 0.05), chars);
              const ok =
                at.font >= 11 &&
                at.font <= 13 &&
                fits(at.x, at.textTop, chars * CHAR * at.font, at.font, mid, half) &&
                fits(at.x, at.iconY - ICON / 2, ICON, ICON, mid, half);
              if (!ok) bad.push(`${slots}/${slot} ${n}/${i} ${chars}`);
            }
          }
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it("keeps the full font where the label has room", () => {
    expect(outerLabel(-18, 18, 8).font).toBe(13);
  });
});
