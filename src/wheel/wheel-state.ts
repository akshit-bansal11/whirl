// Pure wheel behaviour: step(state, event) returns the next state and what to ask Rust for.
import type { ItemRef, ViewItem, WheelModel } from "../lib/types";
import type { Hit } from "./geometry";

export type State = {
  model: WheelModel | null;
  set: number;
  on: number | null;
  ring: number | null;
  kid: number | null;
  query: string;
  holding: ItemRef | null;
  /** The note was closed and the sets behind it are showing. */
  dismissed: boolean;
  /** 0..1 while a conversion runs. */
  progress: number | null;
  /** A file was dropped on a ring that needs a choice, and the wheel waits for it. */
  dropped: boolean;
};
export type Intent =
  | { type: "none" }
  | { type: "activate"; ref: ItemRef }
  | { type: "hold"; ref: ItemRef }
  | { type: "cancelHold" }
  | { type: "cancelConvert" }
  | { type: "close" };
export type WheelEvent =
  | { type: "model"; model: WheelModel }
  | { type: "closed" }
  | { type: "hover"; hit: Hit }
  | { type: "dwell"; slot: number }
  | { type: "press"; hit: Hit }
  | { type: "release" }
  | { type: "drop"; hit: Hit }
  | { type: "key"; key: string; repeat: boolean }
  | { type: "keyup"; key: string }
  | { type: "spin"; delta: number }
  | { type: "progress"; fraction: number }
  /** What a lazy ring holds, fetched after it opened. */
  | { type: "children"; session: number; ref: ItemRef; items: ViewItem[] }
  /** The note timer ran out. */
  | { type: "expire" };
export type Step = { state: State; intent: Intent };
export type Shown = { item: ViewItem; ref: ItemRef } | null;

export const initialState: State = {
  model: null,
  set: 0,
  on: null,
  ring: null,
  kid: null,
  query: "",
  holding: null,
  dismissed: false,
  progress: null,
  dropped: false,
};

const MATCHES = 8;

/** Picking it opens a ring. A lazy ring gets its children after it opens. */
const opens = (item: ViewItem) => item.lazy || item.children !== null;

/** The note on screen, if any. */
export function noteOf(state: State) {
  return state.dismissed ? null : (state.model?.note ?? null);
}

/** A note with nothing behind it closes by itself. One with Undo stays longer. */
export function expires(state: State): boolean {
  return noteOf(state) !== null && state.model?.sets.length === 0;
}

/** The sectors on screen: the active set's slots, or the matches while typing. */
export function shown(state: State): Shown[] {
  const { model, query } = state;
  if (!model || model.waiting || noteOf(state)) return [];
  if (!query) {
    const set = model.sets[state.set];
    if (!set) return [];
    return set.slots.map((item, slot) =>
      item ? { item, ref: { set: set.id, slot, child: null } } : null,
    );
  }
  const needle = query.toLowerCase();
  const found: Shown[] = [];
  const add = (item: ViewItem, ref: ItemRef) => {
    if (found.length < MATCHES && item.label.toLowerCase().includes(needle)) {
      found.push({ item, ref });
    }
  };
  for (const set of model.sets) {
    set.slots.forEach((item, slot) => {
      if (!item || item.lazy) return;
      if (!item.children) {
        add(item, { set: set.id, slot, child: null });
      } else {
        item.children.forEach((c, child) => {
          add(c, { set: set.id, slot, child });
        });
      }
    });
  }
  return found;
}

function childOf(parent: Shown | undefined, child: number): Shown {
  const item = parent?.item.children?.[child];
  return parent && item ? { item, ref: { ...parent.ref, child } } : null;
}

/** The highlighted item: the ring child if one is, else the slot. */
export function current(state: State): Shown {
  const items = shown(state);
  if (state.kid !== null && state.ring !== null) return childOf(items[state.ring], state.kid);
  return state.on === null ? null : (items[state.on] ?? null);
}

function target(state: State, hit: Hit): Shown {
  const items = shown(state);
  if (hit.type === "slot") return items[hit.index] ?? null;
  if (hit.type === "child" && state.ring !== null) return childOf(items[state.ring], hit.index);
  return null;
}

const same = (a: ItemRef, b: ItemRef) =>
  a.set === b.set && a.slot === b.slot && a.child === b.child;

const stay = (state: State): Step => ({ state, intent: { type: "none" } });
const close = (state: State): Step => ({
  state: { ...state, holding: null },
  intent: { type: "close" },
});
const cancel = (state: State): Step => ({
  state: { ...state, holding: null },
  intent: { type: "cancelHold" },
});
const closeRing = (state: State): Step => stay({ ...state, on: state.ring, ring: null, kid: null });

// Escape or a hub press on a note: show the sets behind it, or close if there are none.
const dismiss = (state: State): Step =>
  state.model?.sets.length ? stay({ ...state, dismissed: true }) : close(state);

function commit(state: State, picked: NonNullable<Shown>): Step {
  if (picked.item.hold) {
    return { state: { ...state, holding: picked.ref }, intent: { type: "hold", ref: picked.ref } };
  }
  return { state, intent: { type: "activate", ref: picked.ref } };
}

/** Keyboard pick of whatever is highlighted. */
function pick(state: State): Step {
  const picked = current(state);
  if (!picked) return stay(state);
  if (opens(picked.item)) {
    const empty = picked.item.children?.length === 0;
    return stay({ ...state, ring: state.on, kid: empty ? null : 0 });
  }
  return commit(state, picked);
}

function press(state: State, hit: Hit): Step {
  if (state.progress !== null) {
    if (hit.type === "hub") return { state, intent: { type: "cancelConvert" } };
    return hit.type === "outside" ? close(state) : stay(state);
  }
  if (hit.type === "hub" && noteOf(state)) return dismiss(state);
  if (hit.type === "hub") return state.ring === null ? close(state) : closeRing(state);
  if (hit.type === "outside") return close(state);
  const picked = target(state, hit);
  if (!picked) return stay(state);
  if (hit.type === "slot") {
    const at = { ...state, on: hit.index, kid: null };
    return opens(picked.item) ? stay({ ...at, ring: hit.index }) : commit(at, picked);
  }
  return commit({ ...state, on: null, kid: picked.ref.child }, picked);
}

/** A file drop never guesses: a ring with no default child opens and waits. */
function drop(state: State, hit: Hit): Step {
  if (state.progress !== null) return stay(state);
  const picked = target(state, hit);
  if (!picked || picked.item.lazy) return close(state);
  if (picked.item.children) {
    if (hit.type !== "slot") return close(state);
    const fallback = picked.item.defaultChild;
    if (fallback === null) {
      return stay({ ...state, on: hit.index, ring: hit.index, kid: null, dropped: true });
    }
    const child = childOf(picked, fallback);
    return child && !child.item.hold ? commit(state, child) : close(state);
  }
  // Letting go of a file is not a hold, so a hold item is never run by a drop. Nor does it install.
  return picked.item.hold || picked.ref.set === "install" ? close(state) : commit(state, picked);
}

function hover(state: State, hit: Hit): Step {
  if (state.progress !== null) return stay(state);
  if (state.holding) {
    const under = target(state, hit);
    return under && same(under.ref, state.holding) ? stay(state) : cancel(state);
  }
  const on = hit.type === "slot" ? hit.index : null;
  const kid = hit.type === "child" ? hit.index : null;
  return stay(on === state.on && kid === state.kid ? state : { ...state, on, kid });
}

function spin(state: State, delta: number): Step {
  const count = state.model?.sets.length ?? 0;
  const blocked = state.query || state.holding || state.progress !== null || noteOf(state);
  if (count < 2 || blocked || delta === 0) return stay(state);
  const set = (state.set + Math.sign(delta) + count) % count;
  return stay({ ...state, set, on: null, ring: null, kid: null });
}

function search(state: State, query: string): Step {
  return stay({ ...state, query, on: null, ring: null, kid: null });
}

function arrow(state: State, d: 1 | -1): Step {
  const items = shown(state);
  if (state.kid !== null && state.ring !== null) {
    const n = items[state.ring]?.item.children?.length ?? 0;
    return n ? stay({ ...state, kid: (state.kid + d + n) % n }) : stay(state);
  }
  const filled = items.flatMap((s, i) => (s ? [i] : []));
  if (!filled.length) return stay(state);
  const at = state.on === null ? -1 : filled.indexOf(state.on);
  const next = at < 0 ? 0 : (at + d + filled.length) % filled.length;
  return stay({ ...state, on: filled[next] ?? null, ring: null, kid: null });
}

function digit(state: State, index: number): Step {
  const items = shown(state);
  const child = state.ring === null ? null : childOf(items[state.ring], index);
  const picked = child ?? items[index];
  if (!picked) return stay(state);
  const at = child ? { ...state, kid: index } : { ...state, on: index, ring: null, kid: null };
  // A number key never starts a hold.
  return picked.item.hold ? stay(at) : pick(at);
}

function key(state: State, name: string, repeat: boolean): Step {
  if (state.holding) return name === "Escape" ? cancel(state) : stay(state);
  // Closing the wheel does not cancel a conversion.
  if (state.progress !== null) return name === "Escape" ? close(state) : stay(state);
  if (noteOf(state)) return name === "Escape" ? dismiss(state) : stay(state);
  // Escape gives a waiting drop up: there is nothing to go back to.
  if (state.dropped && name === "Escape") return close(state);
  switch (name) {
    case "Escape":
      if (state.query) return search(state, "");
      return state.ring === null ? close(state) : closeRing(state);
    case "Enter": {
      if (repeat) return stay(state);
      // A ring that is still loading has no child yet, and nothing else is meant.
      if (state.kid !== null && !current(state)) return stay(state);
      if (current(state)) return pick(state);
      const first = shown(state).findIndex((s) => s !== null);
      return first < 0 ? stay(state) : pick({ ...state, on: first, kid: null });
    }
    case "ArrowLeft":
      return arrow(state, -1);
    case "ArrowRight":
      return arrow(state, 1);
    case "ArrowUp": {
      if (state.kid !== null || state.on === null) return stay(state);
      const item = shown(state)[state.on]?.item;
      return item && opens(item) ? pick(state) : stay(state);
    }
    case "ArrowDown":
      return state.ring === null ? stay(state) : closeRing(state);
    case "PageUp":
      return spin(state, -1);
    case "PageDown":
      return spin(state, 1);
    case "Backspace":
      return state.query ? search(state, state.query.slice(0, -1)) : stay(state);
  }
  if (name.length !== 1 || (!state.query && name === " ")) return stay(state);
  // Once a search has started, digits are part of it.
  if (!state.query && /^[1-8]$/.test(name)) return digit(state, Number(name) - 1);
  return search(state, state.query + name);
}

function load(state: State, ref: ItemRef, items: ViewItem[]): Step {
  if (!state.model) return stay(state);
  const sets = state.model.sets.map((set) =>
    set.id === ref.set
      ? {
          ...set,
          slots: set.slots.map((item, i) =>
            item && i === ref.slot ? { ...item, children: items } : item,
          ),
        }
      : set,
  );
  const kid = items.length ? state.kid : null;
  return stay({ ...state, model: { ...state.model, sets }, kid });
}

export function step(state: State, event: WheelEvent): Step {
  if (event.type === "model") {
    return stay({ ...initialState, model: event.model, set: event.model.activeSet });
  }
  if (event.type === "closed") return stay(initialState);
  if (!state.model) return stay(state);
  switch (event.type) {
    case "hover":
      return hover(state, event.hit);
    case "dwell": {
      if (state.holding || state.progress !== null) return stay(state);
      const item = shown(state)[event.slot]?.item;
      const ring = item && opens(item) ? event.slot : null;
      return stay(ring === state.ring ? state : { ...state, ring, kid: null });
    }
    case "press":
      return state.holding ? stay(state) : press(state, event.hit);
    case "release":
      return state.holding ? cancel(state) : stay(state);
    case "drop":
      return drop(state, event.hit);
    case "key":
      return key(state, event.key, event.repeat);
    case "keyup":
      return event.key === "Enter" && state.holding ? cancel(state) : stay(state);
    case "spin":
      return spin(state, event.delta);
    case "progress":
      // The rings close: nothing else can be picked while it runs.
      return stay({
        ...state,
        holding: null,
        on: null,
        ring: null,
        kid: null,
        dropped: false,
        progress: event.fraction,
      });
    case "children":
      return event.session === state.model.session
        ? load(state, event.ref, event.items)
        : stay(state);
    case "expire":
      return expires(state) ? close(state) : stay(state);
  }
}
