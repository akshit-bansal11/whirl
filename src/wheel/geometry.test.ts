import { describe, expect, it } from "vitest";
import { childArc, hit, pt, sectorPath } from "./geometry";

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
});
