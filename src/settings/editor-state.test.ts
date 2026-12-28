import { describe, expect, it } from "vitest";
import type { Child, Config, Slot } from "../lib/types";
import {
  addAppWheel,
  addChild,
  addSet,
  apply,
  type Change,
  moveChild,
  moveSlot,
  newId,
  removeAppWheel,
  removeChild,
  removeSet,
  removeSlot,
  setSlot,
  start,
  undo,
} from "./editor-state";

const firstChild: Child = {
  id: "child-a",
  label: "A",
  icon: "Circle",
  action: { kind: "open", target: "a" },
};
const secondChild: Child = {
  id: "child-b",
  label: "B",
  icon: "Circle",
  action: { kind: "open", target: "b" },
};
const ringSlot: Slot = {
  id: "ring-slot",
  label: "Ring",
  icon: "Circle",
  body: { ring: [firstChild, secondChild] },
};
const plainSlot: Slot = {
  id: "plain-slot",
  label: "Plain",
  icon: "Circle",
  body: { action: { kind: "open", target: "plain" } },
};
const firstSet = { id: "set-a", name: "A", slots: [ringSlot, plainSlot, null] };
const secondSet = { id: "set-b", name: "B", slots: [null] };
const firstApp = { exe: "editor.exe", set: { id: "app-set", name: "Editor", slots: [ringSlot] } };

function makeConfig(): Config {
  return {
    version: 1,
    hotkey: "Ctrl+Space",
    sets: [firstSet, secondSet],
    text: { id: "text-set", name: "Text", slots: [ringSlot] },
    apps: [firstApp],
  };
}

const changes: { name: string; create: (config: Config) => Change }[] = [
  { name: "moveSlot", create: () => moveSlot("set-a", 0, 1) },
  { name: "setSlot", create: () => setSlot("set-a", 1, ringSlot) },
  { name: "removeSlot", create: () => removeSlot("set-a", 0) },
  { name: "addChild", create: () => addChild("set-a", 0) },
  { name: "removeChild", create: () => removeChild("set-a", 0, 0) },
  { name: "moveChild", create: () => moveChild("set-a", 0, 0, 1) },
  { name: "addSet", create: () => addSet() },
  { name: "removeSet", create: () => removeSet("set-b") },
  { name: "addAppWheel", create: () => addAppWheel("NEW.EXE") },
  { name: "removeAppWheel", create: () => removeAppWheel("app-set") },
];

describe("editor state", () => {
  it("starts with the config as the draft and no history", () => {
    const config = makeConfig();
    expect(start(config)).toEqual({ draft: config, past: [], tag: null });
    expect(start(config).draft).toBe(config);
  });

  it.each(changes)("undo restores the exact earlier config after $name", ({ create }) => {
    const config = makeConfig();
    const state = start(config);
    const changed = apply(state, create(config));
    expect(changed.draft).not.toBe(config);
    expect(undo(changed).draft).toBe(config);
  });

  it("does not create history when a change returns the same config", () => {
    const state = start(makeConfig());
    expect(apply(state, () => state.draft)).toBe(state);
  });

  it("groups consecutive changes with the same non-null tag", () => {
    const state = start(makeConfig());
    const first = apply(state, (config) => ({ ...config, hotkey: "A" }), "typing");
    const second = apply(first, (config) => ({ ...config, hotkey: "B" }), "typing");
    expect(second.past).toEqual([state.draft]);
    expect(undo(second).draft).toBe(state.draft);
  });

  it("clears the grouping tag on undo and leaves empty history unchanged", () => {
    const state = start(makeConfig());
    expect(undo(state)).toBe(state);
    const changed = apply(state, (config) => ({ ...config, hotkey: "A" }), "typing");
    expect(undo(changed).tag).toBeNull();
  });

  it("keeps only the most recent 50 config snapshots", () => {
    let state = start(makeConfig());
    for (let index = 0; index < 51; index += 1) {
      state = apply(state, (config) => ({ ...config, hotkey: `key-${index}` }));
    }
    expect(state.past).toHaveLength(50);
    expect(state.past[0]?.hotkey).toBe("key-0");
  });

  it("swaps slots and returns the original config for invalid or unchanged moves", () => {
    const config = makeConfig();
    const moved = moveSlot("set-a", 0, 1)(config);
    const movedSet = moved.sets.find((set) => set.id === "set-a");
    expect(movedSet?.slots[0]).toBe(plainSlot);
    expect(movedSet?.slots[1]).toBe(ringSlot);
    expect(moveSlot("set-a", 0, 0)(config)).toBe(config);
    expect(moveSlot("missing", 0, 1)(config)).toBe(config);
  });

  it("sets or clears only a valid slot", () => {
    const config = makeConfig();
    const changed = setSlot("set-a", 1, ringSlot)(config);
    const removed = removeSlot("set-a", 0)(config);
    expect(changed.sets.find((set) => set.id === "set-a")?.slots[1]).toBe(ringSlot);
    expect(removed.sets.find((set) => set.id === "set-a")?.slots[0]).toBeNull();
    expect(setSlot("set-a", 0, ringSlot)(config)).toBe(config);
    expect(removeSlot("set-a", 20)(config)).toBe(config);
  });

  it("targets text and app sets by their set ids", () => {
    const config = makeConfig();
    const textChanged = removeSlot("text-set", 0)(config);
    const appChanged = removeSlot("app-set", 0)(config);
    expect(textChanged.text.slots[0]).toBeNull();
    expect(appChanged.apps[0]?.set.slots[0]).toBeNull();
    expect(config.text.slots[0]).toBe(ringSlot);
    expect(config.apps[0]?.set.slots[0]).toBe(ringSlot);
  });

  it("adds a default ring child up to the eight-child limit", () => {
    const config = makeConfig();
    const added = addChild("set-a", 0)(config);
    const body = added.sets.find((set) => set.id === "set-a")?.slots[0];
    expect(body).not.toBeNull();
    if (body && typeof body.body !== "string" && "ring" in body.body) {
      expect(body.body.ring).toHaveLength(3);
      expect(body.body.ring[2]).toMatchObject({
        label: "Item",
        icon: "Circle",
        action: { kind: "open", target: "" },
      });
    }

    const fullConfig = makeConfig();
    const fullChildren = Array.from({ length: 8 }, (_, index) => ({
      ...firstChild,
      id: `child-${index}`,
    }));
    const fullSlot: Slot = { ...ringSlot, body: { ring: fullChildren } };
    const cappedConfig: Config = {
      ...fullConfig,
      sets: fullConfig.sets.map((set) =>
        set.id === "set-a" ? { ...set, slots: [fullSlot, ...set.slots.slice(1)] } : set,
      ),
    };
    expect(addChild("set-a", 0)(cappedConfig)).toBe(cappedConfig);
  });

  it("does not remove the last child and swaps valid children", () => {
    const config = makeConfig();
    const moved = moveChild("set-a", 0, 0, 1)(config);
    const movedSlot = moved.sets.find((set) => set.id === "set-a")?.slots[0];
    if (movedSlot && typeof movedSlot.body !== "string" && "ring" in movedSlot.body) {
      expect(movedSlot.body.ring.map((child) => child.id)).toEqual(["child-b", "child-a"]);
    }
    const oneChildSlot: Slot = { ...ringSlot, body: { ring: [firstChild] } };
    const oneChildConfig: Config = {
      ...config,
      sets: config.sets.map((set) =>
        set.id === "set-a" ? { ...set, slots: [oneChildSlot, ...set.slots.slice(1)] } : set,
      ),
    };
    expect(removeChild("set-a", 0, 0)(oneChildConfig)).toBe(oneChildConfig);
    expect(moveChild("set-a", 0, 0, 20)(config)).toBe(config);
  });

  it("adds sets with eight empty slots and stops at eight sets", () => {
    const config = makeConfig();
    const added = addSet()(config);
    expect(added.sets).toHaveLength(3);
    expect(added.sets[2]).toMatchObject({ name: "New set", slots: Array(8).fill(null) });
    const fullConfig: Config = { ...config, sets: Array(8).fill(firstSet) };
    expect(addSet()(fullConfig)).toBe(fullConfig);
  });

  it("does not remove the last set", () => {
    const config = makeConfig();
    const onlySetConfig: Config = { ...config, sets: [firstSet] };
    expect(removeSet("set-a")(onlySetConfig)).toBe(onlySetConfig);
    expect(removeSet("missing")(config)).toBe(config);
  });

  it("adds lowercased executable app wheels only once and caps them at 32", () => {
    const config = makeConfig();
    const added = addAppWheel("NEW.EXE")(config);
    expect(added.apps[1]?.exe).toBe("new.exe");
    expect(addAppWheel("EDITOR.EXE")(config)).toBe(config);
    expect(addAppWheel("not-an-exe")(config)).toBe(config);
    const fullConfig: Config = { ...config, apps: Array(32).fill(firstApp) };
    expect(addAppWheel("new.exe")(fullConfig)).toBe(fullConfig);
  });

  it("removes app wheels by their set id", () => {
    const config = makeConfig();
    expect(removeAppWheel("app-set")(config).apps).toHaveLength(0);
    expect(removeAppWheel("missing")(config)).toBe(config);
  });

  it("creates unique ids in the documented format", () => {
    const first = newId();
    const second = newId();
    expect(first).toMatch(/^s-[a-z0-9]+-\d+$/);
    expect(second).not.toBe(first);
  });
});
