import { describe, expect, it } from "vitest";
import type { ViewItem, WheelModel } from "../lib/types";
import {
  current,
  initialState,
  type State,
  type Step,
  shown,
  step,
  type WheelEvent,
} from "./wheel-state";

const item = (label: string, extra: Partial<ViewItem> = {}): ViewItem => ({
  label,
  icon: "Circle",
  hold: false,
  lazy: false,
  children: null,
  defaultChild: null,
  ...extra,
});

// Slots: 0 ring, 1 leaf, 2 empty, 3 hold, 4 ring with a default child.
const model: WheelModel = {
  session: 1,
  mode: "hotkey",
  title: "Everything",
  waiting: false,
  activeSet: 0,
  note: null,
  sets: [
    {
      id: "a",
      name: "Everything",
      slots: [
        item("Apps", { children: [item("Notepad"), item("Calc"), item("Off", { hold: true })] }),
        item("Snip"),
        null,
        item("Restart", { hold: true }),
        item("Format", { children: [item("JPG"), item("PNG")], defaultChild: 1 }),
        null,
        null,
        null,
      ],
    },
    { id: "b", name: "More", slots: [item("Next"), null, null, null, null, null, null, null] },
  ],
};

const open = step(initialState, { type: "model", model }).state;
const run = (state: State, ...events: WheelEvent[]): Step =>
  events.reduce<Step>((acc, event) => step(acc.state, event), { state, intent: { type: "none" } });
const key = (name: string, repeat = false): WheelEvent => ({ type: "key", key: name, repeat });
const keys = (...names: string[]) => names.map((name) => key(name));
const slot = (index: number) => ({ type: "slot" as const, index });
const ref = (set: string, at: number, child: number | null = null) => ({ set, slot: at, child });

describe("wheel state", () => {
  it("refs name the owning set and the index in it", () => {
    expect(shown(open)[1]?.ref).toEqual(ref("a", 1));
    expect(run(open, key("PageDown"), key("Enter")).intent).toEqual({
      type: "activate",
      ref: ref("b", 0),
    });
  });

  it("Escape clears the query, then closes the ring, then the wheel", () => {
    expect(run(open, ...keys("s", "Escape")).state.query).toBe("");
    const ringClosed = run(open, ...keys("1", "Escape"));
    expect(ringClosed.state).toMatchObject({ ring: null, kid: null, on: 0 });
    expect(run(open, key("Escape")).intent).toEqual({ type: "close" });
  });

  it("Enter highlights the first item and picks it, and ignores repeats", () => {
    expect(run(open, key("Enter")).state).toMatchObject({ on: 0, ring: 0, kid: 0 });
    expect(run(open, key("Enter", true)).state).toBe(open);
  });

  it("keyboard pick opens a ring, holds a hold item, else activates", () => {
    expect(run(open, ...keys("ArrowRight", "Enter")).state).toMatchObject({ ring: 0, kid: 0 });
    expect(run(open, ...keys("ArrowRight", "ArrowRight", "Enter")).intent).toEqual({
      type: "activate",
      ref: ref("a", 1),
    });
    expect(run(open, ...keys("ArrowRight", "ArrowRight", "ArrowRight", "Enter")).intent).toEqual({
      type: "hold",
      ref: ref("a", 3),
    });
  });

  it("left and right cycle children, else filled slots", () => {
    expect(run(open, ...keys("Enter", "ArrowLeft")).state.kid).toBe(2);
    const skipped = run(open, ...keys("ArrowRight", "ArrowRight", "ArrowRight"));
    expect(skipped.state).toMatchObject({ on: 3, ring: null });
  });

  it("up opens a ring and down closes it", () => {
    const up = run(open, ...keys("ArrowRight", "ArrowUp"));
    expect(up.state).toMatchObject({ ring: 0, kid: 0 });
    expect(run(up.state, key("ArrowDown")).state).toMatchObject({ ring: null, on: 0 });
  });

  it("digits pick a child or a slot, and only highlight a hold item", () => {
    expect(run(open, key("2")).intent).toEqual({ type: "activate", ref: ref("a", 1) });
    expect(run(open, ...keys("1", "2")).intent).toEqual({ type: "activate", ref: ref("a", 0, 1) });
    const held = run(open, key("4"));
    expect(held.intent).toEqual({ type: "none" });
    expect(held.state.on).toBe(3);
    expect(run(open, ...keys("1", "3")).intent).toEqual({ type: "none" });
  });

  it("paging and the mouse wheel spin sets and reset the highlight", () => {
    expect(run(open, ...keys("1", "PageDown")).state).toMatchObject({
      set: 1,
      on: null,
      ring: null,
      kid: null,
    });
    expect(run(open, { type: "spin", delta: -100 }).state.set).toBe(1);
    expect(run(open, key("s"), { type: "spin", delta: 100 }).state.set).toBe(0);
  });

  it("typing builds a query and Backspace shortens it", () => {
    expect(run(open, ...keys("n", "o", "Backspace")).state.query).toBe("n");
    expect(run(open, ...keys("n", "1")).state.query).toBe("n1");
  });

  it("a query shows matching leaves from all sets with their own refs", () => {
    const found = shown(run(open, key("N")).state).map((s) => s?.ref);
    expect(found).toEqual([ref("a", 0, 0), ref("a", 1), ref("a", 4, 1), ref("b", 0)]);
  });

  it("a press holds, and release or leaving cancels", () => {
    const held = run(open, { type: "press", hit: slot(3) });
    expect(held.intent).toEqual({ type: "hold", ref: ref("a", 3) });
    expect(run(held.state, { type: "release" }).intent).toEqual({ type: "cancelHold" });
    expect(run(held.state, { type: "hover", hit: slot(1) }).intent).toEqual({
      type: "cancelHold",
    });
    expect(run(held.state, { type: "hover", hit: slot(3) }).state.holding).toEqual(ref("a", 3));
  });

  it("a press on the hub closes the ring, else the wheel", () => {
    const hub: WheelEvent = { type: "press", hit: { type: "hub" } };
    const ringed = run(open, { type: "press", hit: slot(0) });
    expect(run(ringed.state, hub).state.ring).toBeNull();
    expect(run(open, hub).intent).toEqual({ type: "close" });
  });

  it("a press outside closes, and on nothing does nothing", () => {
    expect(run(open, { type: "press", hit: { type: "outside" } }).intent).toEqual({
      type: "close",
    });
    expect(run(open, { type: "press", hit: { type: "none" } }).state).toBe(open);
  });

  it("a press on a ring parent opens its ring", () => {
    const ringed = run(open, { type: "press", hit: slot(0) });
    expect(ringed.state).toMatchObject({ ring: 0, kid: null });
  });

  it("releasing Enter cancels a hold", () => {
    const held = run(open, ...keys("ArrowRight", "ArrowRight", "ArrowRight", "Enter"));
    expect(run(held.state, { type: "keyup", key: "Enter" }).intent).toEqual({
      type: "cancelHold",
    });
  });

  it("dwell switches the ring", () => {
    const ringed = run(open, { type: "dwell", slot: 0 });
    expect(ringed.state.ring).toBe(0);
    expect(run(ringed.state, { type: "dwell", slot: 1 }).state.ring).toBeNull();
  });

  it("a note or a waiting wheel has no items", () => {
    const note = step(initialState, {
      type: "model",
      model: { ...model, note: { text: "No", undo: false } },
    }).state;
    expect(shown(note)).toEqual([]);
    expect(current(note)).toBeNull();
    expect(shown({ ...open, model: { ...model, waiting: true } })).toEqual([]);
  });

  it("closed resets", () => {
    expect(run(open, { type: "closed" }).state).toBe(initialState);
  });
});

describe("lazy ring", () => {
  const lazy: WheelModel = {
    ...model,
    sets: [{ id: "a", name: "Everything", slots: [item("Windows", { lazy: true })] }],
  };
  const start = step(initialState, { type: "model", model: lazy }).state;
  const load = (items: ViewItem[], session = 1): WheelEvent => ({
    type: "children",
    session,
    ref: ref("a", 0),
    items,
  });

  it("opens by key, digit, press or dwell", () => {
    for (const event of [key("1"), { type: "press", hit: slot(0) } as const]) {
      expect(run(start, event).state.ring).toBe(0);
    }
    expect(run(start, { type: "dwell", slot: 0 }).state.ring).toBe(0);
    expect(run(start, ...keys("ArrowRight", "ArrowUp")).state).toMatchObject({ ring: 0, kid: 0 });
  });

  it("Enter does nothing while loading, then picks a loaded child", () => {
    const loading = run(start, ...keys("1", "Enter"));
    expect(loading.intent).toEqual({ type: "none" });
    expect(run(loading.state, load([item("Notes")]), key("Enter")).intent).toEqual({
      type: "activate",
      ref: ref("a", 0, 0),
    });
  });

  it("an empty list highlights no child, and another session is ignored", () => {
    expect(run(start, key("1"), load([])).state).toMatchObject({ ring: 0, kid: null });
    expect(run(start, key("1"), load([item("Notes")], 2)).state.model).toBe(lazy);
  });
});

describe("file drop", () => {
  const drop = (state: State, at: number) => step(state, { type: "drop", hit: slot(at) });

  it("activates a leaf or the default child", () => {
    expect(drop(open, 1).intent).toEqual({ type: "activate", ref: ref("a", 1) });
    expect(drop(open, 4).intent).toEqual({ type: "activate", ref: ref("a", 4, 1) });
  });

  it("opens a ring with no default child and waits", () => {
    const waiting = drop(open, 0);
    expect(waiting.intent).toEqual({ type: "none" });
    expect(waiting.state).toMatchObject({ ring: 0, dropped: true });
    expect(step(waiting.state, key("Escape")).intent).toEqual({ type: "close" });
    const press = step(waiting.state, { type: "press", hit: { type: "child", index: 0 } });
    expect(press.intent).toEqual({ type: "activate", ref: ref("a", 0, 0) });
    expect(step(waiting.state, { type: "press", hit: { type: "outside" } }).intent).toEqual({
      type: "close",
    });
    const child = step(waiting.state, { type: "drop", hit: { type: "child", index: 1 } });
    expect(child.intent).toEqual({ type: "activate", ref: ref("a", 0, 1) });
  });

  it("closes on the hub, outside, nothing, an empty slot or a hold item", () => {
    for (const type of ["hub", "outside", "none"] as const) {
      expect(step(open, { type: "drop", hit: { type } }).intent).toEqual({ type: "close" });
    }
    expect(drop(open, 2).intent).toEqual({ type: "close" });
    expect(drop(open, 3).intent).toEqual({ type: "close" });
  });

  it("closes on a child hit that is not a ring item, and while the files are unknown", () => {
    const child = { type: "child" as const, index: 0 };
    expect(step(open, { type: "drop", hit: child }).intent).toEqual({ type: "close" });
    const unknown = { ...model, waiting: true, sets: [] };
    const waiting = step(initialState, { type: "model", model: unknown }).state;
    expect(drop(waiting, 0).intent).toEqual({ type: "close" });
  });

  it("never installs from a drop, only from a press or a key", () => {
    const sets = [{ id: "install", name: "Convert", slots: [item("Install")] }];
    const install = step(initialState, { type: "model", model: { ...model, sets } }).state;
    expect(drop(install, 0).intent).toEqual({ type: "close" });
    const activate = { type: "activate", ref: ref("install", 0) };
    expect(step(install, { type: "press", hit: slot(0) }).intent).toEqual(activate);
    expect(step(install, key("Enter")).intent).toEqual(activate);
  });
});

const note = (undo: boolean, sets = model.sets): State =>
  step(initialState, {
    type: "model",
    model: { ...model, sets, note: { text: "No", undo } },
  }).state;
const hub = { type: "hub" as const };

describe("corrections", () => {
  it("a press on an ordinary item activates it", () => {
    expect(run(open, { type: "press", hit: slot(1) }).intent).toEqual({
      type: "activate",
      ref: ref("a", 1),
    });
  });

  it("drag movement highlights slots and opens rings", () => {
    const dragging = step(initialState, { type: "model", model: { ...model, mode: "drag" } }).state;
    const over = run(dragging, { type: "hover", hit: slot(0) }, { type: "dwell", slot: 0 });
    expect(over.state).toMatchObject({ on: 0, ring: 0 });
    const left = run(over.state, { type: "hover", hit: { type: "none" } });
    expect(left.state).toMatchObject({ on: null, kid: null });
  });

  it("a new model or a close never carries a hold over", () => {
    const held = run(open, { type: "press", hit: slot(3) }).state;
    expect(run(held, { type: "model", model }).state).toEqual(open);
    expect(run(held, { type: "closed" }).state).toBe(initialState);
  });

  it("a note over sets is dismissed by Escape or the hub", () => {
    for (const event of [key("Escape"), { type: "press", hit: hub } as const]) {
      const after = run(note(false), event);
      expect(after.intent).toEqual({ type: "none" });
      expect(shown(after.state)).toHaveLength(8);
    }
  });

  it("a note with no sets is closed by Escape or the hub", () => {
    expect(run(note(false, []), key("Escape")).intent).toEqual({ type: "close" });
    expect(run(note(true, []), { type: "press", hit: hub }).intent).toEqual({ type: "close" });
  });

  it("only a note with no sets expires", () => {
    expect(run(note(false, []), { type: "expire" }).intent).toEqual({ type: "close" });
    expect(run(note(true, []), { type: "expire" }).intent).toEqual({ type: "close" });
    expect(run(note(false), { type: "expire" }).intent).toEqual({ type: "none" });
  });

  it("while working, the hub cancels the conversion until the next model", () => {
    const working = run(open, { type: "progress", fraction: 0 }).state;
    expect(run(working, { type: "press", hit: hub }).intent).toEqual({ type: "cancelConvert" });
    expect(run(working, { type: "press", hit: slot(1) }).intent).toEqual({ type: "none" });
    expect(run(working, { type: "model", model }).state.progress).toBeNull();
  });
});
