import type { Child, Config, SetDef, Slot } from "../lib/types";

export type EditorState = { draft: Config; past: Config[]; tag: string | null };
export type Change = (c: Config) => Config;

let idCounter = 0;

export function newId(): string {
  idCounter += 1;
  return `s-${Date.now().toString(36)}-${idCounter}`;
}

export function start(c: Config): EditorState {
  return { draft: c, past: [], tag: null };
}

export function apply(state: EditorState, change: Change, tag: string | null = null): EditorState {
  const draft = change(state.draft);
  if (draft === state.draft) return state;

  const past =
    tag !== null && tag === state.tag ? state.past : [...state.past, state.draft].slice(-50);
  return { draft, past, tag };
}

export function undo(state: EditorState): EditorState {
  if (state.past.length === 0) return state;
  const draft = state.past[state.past.length - 1];
  if (draft === undefined) return state;
  return {
    draft,
    past: state.past.slice(0, -1),
    tag: null,
  };
}

function updateSet(c: Config, setId: string, update: (set: SetDef) => SetDef): Config {
  const setIndex = c.sets.findIndex((set) => set.id === setId);
  if (setIndex !== -1) {
    const current = c.sets[setIndex];
    if (current === undefined) return c;
    const updated = update(current);
    if (updated === current) return c;
    const sets = c.sets.map((set, index) => (index === setIndex ? updated : set));
    return { ...c, sets };
  }

  if (c.text.id === setId) {
    const text = update(c.text);
    return text === c.text ? c : { ...c, text };
  }

  const appIndex = c.apps.findIndex((app) => app.set.id === setId);
  if (appIndex === -1) return c;
  const current = c.apps[appIndex];
  if (current === undefined) return c;
  const set = update(current.set);
  if (set === current.set) return c;
  const apps = c.apps.map((app, index) => (index === appIndex ? { ...app, set } : app));
  return { ...c, apps };
}

function validIndex(index: number, length: number): boolean {
  return Number.isInteger(index) && index >= 0 && index < length;
}

function ringChildren(slot: Slot | null) {
  if (slot === null || typeof slot.body === "string" || !("ring" in slot.body)) return null;
  return slot.body.ring;
}

function updateSlot(
  set: SetDef,
  index: number,
  update: (slot: Slot | null) => Slot | null,
): SetDef {
  if (!validIndex(index, set.slots.length)) return set;
  const current = set.slots[index];
  if (current === undefined) return set;
  const slot = update(current);
  if (slot === current) return set;
  const slots = set.slots.map((existing, slotIndex) => (slotIndex === index ? slot : existing));
  return { ...set, slots };
}

export function moveSlot(setId: string, from: number, to: number): Change {
  return (c) =>
    updateSet(c, setId, (set) => {
      if (!validIndex(from, set.slots.length) || !validIndex(to, set.slots.length) || from === to) {
        return set;
      }
      const fromSlot = set.slots[from];
      const toSlot = set.slots[to];
      if (fromSlot === undefined || toSlot === undefined) return set;
      const slots = set.slots.map((slot, index) => {
        if (index === from) return toSlot;
        if (index === to) return fromSlot;
        return slot;
      });
      return { ...set, slots };
    });
}

export function setSlot(setId: string, index: number, slot: Slot | null): Change {
  return (c) =>
    updateSet(c, setId, (set) =>
      updateSlot(set, index, (current) => (current === slot ? current : slot)),
    );
}

export function removeSlot(setId: string, index: number): Change {
  return (c) =>
    updateSet(c, setId, (set) =>
      updateSlot(set, index, (current) => (current === null ? current : null)),
    );
}

export function addChild(setId: string, index: number): Change {
  return (c) =>
    updateSet(c, setId, (set) =>
      updateSlot(set, index, (slot) => {
        const children = ringChildren(slot);
        if (children === null || children.length >= 8 || slot === null) return slot;
        const child: Child = {
          id: newId(),
          label: "Item",
          icon: "Circle",
          action: { kind: "open", target: "" },
        };
        return { ...slot, body: { ring: [...children, child] } };
      }),
    );
}

export function removeChild(setId: string, index: number, child: number): Change {
  return (c) =>
    updateSet(c, setId, (set) =>
      updateSlot(set, index, (slot) => {
        const children = ringChildren(slot);
        if (
          children === null ||
          children.length <= 1 ||
          !validIndex(child, children.length) ||
          slot === null
        ) {
          return slot;
        }
        return {
          ...slot,
          body: { ring: children.filter((_, childIndex) => childIndex !== child) },
        };
      }),
    );
}

export function moveChild(setId: string, index: number, from: number, to: number): Change {
  return (c) =>
    updateSet(c, setId, (set) =>
      updateSlot(set, index, (slot) => {
        const children = ringChildren(slot);
        if (
          children === null ||
          !validIndex(from, children.length) ||
          !validIndex(to, children.length) ||
          from === to ||
          slot === null
        ) {
          return slot;
        }
        const fromChild = children[from];
        const toChild = children[to];
        if (fromChild === undefined || toChild === undefined) return slot;
        const ring = children.map((child, childIndex) => {
          if (childIndex === from) return toChild;
          if (childIndex === to) return fromChild;
          return child;
        });
        return { ...slot, body: { ring } };
      }),
    );
}

export function addSet(): Change {
  return (c) => {
    if (c.sets.length >= 8) return c;
    const set: SetDef = {
      id: newId(),
      name: "New set",
      slots: Array.from({ length: 8 }, () => null),
    };
    return { ...c, sets: [...c.sets, set] };
  };
}

export function removeSet(setId: string): Change {
  return (c) => {
    if (c.sets.length <= 1) return c;
    const index = c.sets.findIndex((set) => set.id === setId);
    if (index === -1) return c;
    return { ...c, sets: c.sets.filter((_, setIndex) => setIndex !== index) };
  };
}

export function addAppWheel(exe: string): Change {
  return (c) => {
    const normalizedExe = exe.toLowerCase();
    if (
      !normalizedExe.endsWith(".exe") ||
      c.apps.length >= 32 ||
      c.apps.some((app) => app.exe.toLowerCase() === normalizedExe)
    ) {
      return c;
    }
    const set: SetDef = {
      id: newId(),
      name: normalizedExe,
      slots: Array.from({ length: 8 }, () => null),
    };
    return { ...c, apps: [...c.apps, { exe: normalizedExe, set }] };
  };
}

export function removeAppWheel(setId: string): Change {
  return (c) => {
    const index = c.apps.findIndex((app) => app.set.id === setId);
    if (index === -1) return c;
    return { ...c, apps: c.apps.filter((_, appIndex) => appIndex !== index) };
  };
}
