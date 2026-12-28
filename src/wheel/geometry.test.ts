import { expect, test } from "vitest";
import { pt, sectorPath } from "./geometry";

test("pt measures clockwise from up", () => {
  expect(pt(100, 0)).toEqual([260, 160]);
  expect(pt(100, 90)).toEqual([360, 260]);
});

test("sectorPath is a closed path", () => {
  const { body } = sectorPath(68, 172, -22.5, 22.5, 1.5);
  expect(body.startsWith("M")).toBe(true);
  expect(body.endsWith("Z")).toBe(true);
});
