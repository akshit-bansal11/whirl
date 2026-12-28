import { describe, expect, it } from "vitest";
import { ICON_NAMES } from "../lib/icons";
import { iconLabel, shortcutLabel } from "./config-helpers";

describe("shortcutLabel", () => {
  it.each([
    ["Alt+KeyQ", "Alt+Q"],
    ["Ctrl+Digit1", "Ctrl+1"],
    ["Alt+Space", "Alt+Space"],
    ["Ctrl+Shift+F2", "Ctrl+Shift+F2"],
    ["Super+Backquote", "Win+`"],
  ])("shows %s as %s", (stored, shown) => {
    expect(shortcutLabel(stored)).toBe(shown);
  });
});

describe("iconLabel", () => {
  it("splits code names into plain words", () => {
    expect(iconLabel("LayoutGrid")).toBe("Layout grid");
    expect(iconLabel("StickyNote")).toBe("Sticky note");
    expect(iconLabel("Trash2")).toBe("Trash");
  });

  it("gives every icon its own name", () => {
    expect(new Set(ICON_NAMES.map(iconLabel)).size).toBe(ICON_NAMES.length);
  });
});
