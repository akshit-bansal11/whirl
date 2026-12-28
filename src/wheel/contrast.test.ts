import { describe, expect, it } from "vitest";
import { HUE } from "./geometry";

// Slate values from tokens.css and the selected mix from wheel.css.
const DISC = "#1d1d1f";
const TEXT = "#f4f4f5";
const MIX = 0.42;

type Triple = [number, number, number];

function linear(hex: string): Triple {
  const channel = (at: number) => {
    const c = Number.parseInt(hex.slice(at, at + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return [channel(1), channel(3), channel(5)];
}

function toOklab([r, g, b]: Triple): Triple {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function fromOklab([L, A, B]: Triple): Triple {
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

const luminance = ([r, g, b]: Triple) => 0.2126 * r + 0.7152 * g + 0.0722 * b;

function contrast(a: Triple, b: Triple): number {
  const [la, lb] = [luminance(a), luminance(b)];
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function mix(hue: string): Triple {
  const [h, d] = [toOklab(linear(hue)), toOklab(linear(DISC))];
  const at = (i: 0 | 1 | 2) => h[i] * MIX + d[i] * (1 - MIX);
  return fromOklab([at(0), at(1), at(2)]);
}

describe("slate contrast", () => {
  it.each(HUE)("%s reads on the disc", (hue) => {
    expect(contrast(linear(hue), linear(DISC))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(HUE)("text reads on a selected %s sector", (hue) => {
    expect(contrast(linear(TEXT), mix(hue))).toBeGreaterThanOrEqual(4.5);
  });
});
