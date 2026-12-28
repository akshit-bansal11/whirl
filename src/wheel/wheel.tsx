import { type CSSProperties, useCallback, useEffect, useRef, useState } from "react";
import { iconFor } from "../lib/icons";
import * as ipc from "../lib/ipc";
import type { ViewItem } from "../lib/types";
import {
  C,
  childArc,
  G,
  HUB,
  HUE,
  hit,
  ICON,
  LABEL_MAX,
  OUTER,
  outerLabel,
  pt,
  R,
  SIZE,
  sectorPath,
} from "./geometry";
import {
  current,
  expires,
  initialState,
  noteOf,
  type State,
  shown,
  step,
  type WheelEvent,
} from "./wheel-state";

const DWELL_MS = 180;
const HOLD_MS = 1600;
const NOTE_MS = 5000;
const UNDO_NOTE_MS = 10000;
// A dropped file waits this long for a choice, counted from the last hover or key press.
const IDLE_MS = 20000;
const GROOVES = [1, 2, 3, 4, 5, 6, 7, 8];
const NOTE_SIDE = 224;

// Rust reports failures the user can act on as a note. A rejection left here is a stale session.
const ignore = () => {};

const clip = (text: string, max: number) =>
  text.length > max ? `${text.slice(0, max - 1)}…` : text;

function hitAt(state: State, x: number, y: number) {
  const items = shown(state);
  const { ring } = state;
  const count = ring === null ? 0 : (items[ring]?.item.children?.length ?? 0);
  return hit(x, y, items.length, ring !== null && count ? { slot: ring, count } : null);
}

type SectorProps = {
  id: string;
  item: ViewItem | null;
  hue: number;
  selected: boolean;
  r0: number;
  r1: number;
  a0: number;
  a1: number;
  gap: number;
};

function Sector({ id, item, hue, selected, r0, r1, a0, a1, gap }: SectorProps) {
  const path = sectorPath(r0, r1, a0, a1, gap);
  if (!item) return <path className="empty" d={path.body} />;
  const outer = gap > 2;
  const label = outer ? clip(item.label, LABEL_MAX) : item.label;
  const size = outer ? ICON : 24;
  let at: { x: number; iconY: number; textY: number; font?: number };
  if (outer) {
    at = outerLabel(a0, a1, label.length);
  } else {
    const [x, y] = pt((r0 + r1) / 2 + r1 * 0.03, (a0 + a1) / 2);
    at = { x, iconY: y - 10, textY: y + 18 };
  }
  const Icon = iconFor(item.icon);
  const style: CSSProperties & { "--h"?: string } = { "--h": HUE[hue % HUE.length] };
  return (
    <g
      id={id}
      className={selected ? "s on" : "s"}
      role="menuitem"
      tabIndex={-1}
      aria-label={item.detail ? `${item.label}, ${item.detail}` : item.label}
      aria-haspopup={item.children || item.lazy ? "menu" : undefined}
      style={style}
    >
      <path className="b" d={path.body} />
      <path className="r" d={path.rim} />
      <Icon x={at.x - size / 2} y={at.iconY - size / 2} size={size} aria-hidden="true" />
      <text x={at.x} y={at.textY} style={at.font ? { fontSize: at.font } : undefined}>
        {label}
      </text>
    </g>
  );
}

function hubLines(state: State) {
  const { model, query } = state;
  if (!model) return { top: "", middle: "", low: "" };
  if (state.progress !== null) return { top: model.title, middle: "Working", low: "" };
  if (model.waiting) return { top: "", middle: "Waiting", low: "for a file" };
  const set = model.sets[state.set];
  const picked = current(state)?.item;
  const items = shown(state);
  const titled = model.mode === "drag" || set?.id === "convert" || set?.id === "install";
  const top = query ? "Find" : titled ? model.title : (set?.name ?? "");
  const found = items.length ? query : "No match";
  const open = state.ring === null ? null : items[state.ring]?.item;
  const empty = open?.lazy && open.children?.length === 0;
  const idle = query ? found : "Whirl";
  const middle = empty ? "No windows" : (picked?.label ?? idle);
  const pages = !query && model.sets.length > 1;
  const hint = picked?.hold
    ? "hold"
    : !picked && pages
      ? `set ${state.set + 1} of ${model.sets.length}`
      : "";
  const detail = picked?.detail;
  return { top, middle, low: detail ? clip(detail, 15) : hint, detail };
}

export function Wheel() {
  const [state, setState] = useState(initialState);
  const [turn, setTurn] = useState(0);
  const latest = useRef(initialState);
  const svg = useRef<HTMLDivElement>(null);
  const dwell = useRef<{ slot: number; timer: number } | null>(null);
  const ringSent = useRef<{ session: number | undefined; open: boolean }>({
    session: undefined,
    open: false,
  });

  const idle = useRef<number | null>(null);
  const undoButton = useRef<HTMLButtonElement>(null);

  const restartIdle = useCallback(() => {
    if (idle.current !== null) window.clearTimeout(idle.current);
    idle.current = null;
    const { model, dropped } = latest.current;
    if (!model || !dropped) return;
    idle.current = window.setTimeout(
      () => ipc.closeWheel(model.session, true).catch(ignore),
      IDLE_MS,
    );
  }, []);

  const dispatch = useCallback((event: WheelEvent) => {
    const before = latest.current;
    const { state: next, intent } = step(before, event);
    latest.current = next;
    setState(next);
    if (event.type === "model") setTurn(0);
    else if (next.set !== before.set && next.model) {
      const back =
        event.type === "spin" ? event.delta < 0 : "key" in event && event.key === "PageUp";
      setTurn(back ? -1 : 1);
    }
    const session = before.model?.session;
    if (session !== undefined) {
      if (intent.type === "activate") ipc.activate(session, intent.ref).catch(ignore);
      if (intent.type === "hold") ipc.beginHold(session, intent.ref).catch(ignore);
      if (intent.type === "cancelHold") ipc.cancelHold().catch(ignore);
      if (intent.type === "cancelConvert") ipc.cancelConvert().catch(ignore);
      if (intent.type === "close") ipc.closeWheel(session).catch(ignore);
    }
    return intent;
  }, []);

  const stopDwell = useCallback(() => {
    if (dwell.current) window.clearTimeout(dwell.current.timer);
    dwell.current = null;
  }, []);

  // Pointer and file-drag movement, in wheel units.
  const move = useCallback(
    (x: number, y: number) => {
      const under = hitAt(latest.current, x, y);
      dispatch({ type: "hover", hit: under });
      restartIdle();
      if (under.type !== "slot") stopDwell();
      else if (dwell.current?.slot !== under.index) {
        stopDwell();
        const slot = under.index;
        const timer = window.setTimeout(() => dispatch({ type: "dwell", slot }), DWELL_MS);
        dwell.current = { slot, timer };
      }
    },
    [dispatch, stopDwell, restartIdle],
  );

  const leave = useCallback(() => {
    stopDwell();
    dispatch({ type: "hover", hit: { type: "none" } });
  }, [dispatch, stopDwell]);

  useEffect(() => {
    let gone = false;
    const listening = Promise.all([
      ipc.onModel((model) => {
        stopDwell();
        dispatch({ type: "model", model });
      }),
      ipc.onClosed(() => {
        stopDwell();
        dispatch({ type: "closed" });
      }),
      ipc.onProgress(({ fraction }) => {
        stopDwell();
        dispatch({ type: "progress", fraction });
      }),
      ipc.onDrag(({ x, y }) => move(x, y)),
      ipc.onLeave(leave),
      ipc.onDrop(({ x, y }) => {
        stopDwell();
        const intent = dispatch({ type: "drop", hit: hitAt(latest.current, x, y) });
        restartIdle();
        const { model, ring } = latest.current;
        // Sent even if the ring was already open: after a drop Rust takes focus on this call.
        if (intent.type === "none" && model && ring !== null) {
          ipc.setRing(model.session, true).catch(ignore);
        }
      }),
    ]);
    listening.then(() => {
      if (!gone) ipc.wheelMounted().catch(ignore);
    });
    return () => {
      gone = true;
      stopDwell();
      listening.then((stops) => {
        for (const stop of stops) stop();
      });
    };
  }, [dispatch, move, leave, stopDwell, restartIdle]);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || !latest.current.model) return;
      // The Undo button takes its own keys.
      if (e.target instanceof HTMLButtonElement && ["Enter", " ", "Tab"].includes(e.key)) return;
      e.preventDefault();
      dispatch({ type: "key", key: e.key, repeat: e.repeat });
      restartIdle();
    };
    const up = (e: KeyboardEvent) => dispatch({ type: "keyup", key: e.key });
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
    };
  }, [dispatch, restartIdle]);

  const { model, ring, holding, dropped } = state;
  const session = model?.session;
  const ringOpen = ring !== null;

  // Once per session: focus, then report after the first painted frame.
  useEffect(() => {
    if (session === undefined) return;
    svg.current?.focus();
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        ipc.painted(session).catch(ignore);
      });
    });
    return () => cancelAnimationFrame(frame);
  }, [session]);

  useEffect(() => {
    if (ringSent.current.session !== session) ringSent.current = { session, open: false };
    if (session === undefined || ringSent.current.open === ringOpen) return;
    ringSent.current.open = ringOpen;
    ipc.setRing(session, ringOpen).catch(ignore);
  }, [session, ringOpen]);

  useEffect(() => {
    if (session === undefined || !holding) return;
    const timer = window.setTimeout(() => {
      ipc.activate(session, holding).catch(ignore);
    }, HOLD_MS);
    return () => window.clearTimeout(timer);
  }, [session, holding]);

  // A lazy ring is asked for each time it opens, so the list is current.
  const lazy = ring !== null && shown(state)[ring]?.item.lazy;
  useEffect(() => {
    if (session === undefined || ring === null || !lazy) return;
    const ref = shown(latest.current)[ring]?.ref;
    if (!ref) return;
    ipc
      .ringChildren(session, ref)
      .then((items) => dispatch({ type: "children", session, ref, items }))
      .catch(ignore);
  }, [session, ring, lazy, dispatch]);

  useEffect(() => {
    if (session !== undefined && dropped) restartIdle();
    return () => {
      if (idle.current !== null) window.clearTimeout(idle.current);
    };
  }, [session, dropped, restartIdle]);

  const note = noteOf(state);
  const undoable = note?.undo ?? false;
  const closing = expires(state);
  useEffect(() => {
    if (session === undefined || !closing) return;
    const ms = undoable ? UNDO_NOTE_MS : NOTE_MS;
    const timer = window.setTimeout(() => dispatch({ type: "expire" }), ms);
    return () => window.clearTimeout(timer);
  }, [session, closing, undoable, dispatch]);

  // Enter or Space then undoes, without a mouse.
  useEffect(() => {
    if (session !== undefined && undoable) undoButton.current?.focus();
  }, [session, undoable]);
  const items = shown(state);
  const { top, middle, low, detail } = hubLines(state);
  const children = ring === null ? null : (items[ring]?.item.children ?? null);
  const arc = ring !== null && children ? childArc(ring, items.length, children.length) : null;
  const width = 360 / items.length;
  const sectors = items.map((entry, i) => ({
    id: `s${i}`,
    item: entry?.item ?? null,
    hue: i,
    selected: i === ring || (i === state.on && state.kid === null),
    a0: (i - 0.5) * width,
    a1: (i + 0.5) * width - (items.length > 1 ? 0 : 0.05),
  }));
  const kids =
    ring !== null && children && arc
      ? children.map((item, i) => ({
          id: `k${i}`,
          item,
          hue: ring + i + 1,
          selected: i === state.kid,
          a0: arc.start + (i - 0.5) * arc.width,
          a1: arc.start + (i + 0.5) * arc.width - (children.length > 1 ? 0 : 0.05),
        }))
      : [];
  const active =
    state.kid !== null && kids.length
      ? `k${state.kid}`
      : state.on !== null && items[state.on]
        ? `s${state.on}`
        : undefined;

  const spin = turn > 0 ? "spin-next" : "spin-prev";

  const toUnits = (e: { clientX: number; clientY: number; currentTarget: Element }) => {
    const box = e.currentTarget.getBoundingClientRect();
    return [
      ((e.clientX - box.left) * SIZE) / box.width,
      ((e.clientY - box.top) * SIZE) / box.height,
    ] as const;
  };

  return (
    <>
      {model && (
        <div
          key={model.session}
          ref={svg}
          className="wheel"
          role="menu"
          tabIndex={0}
          aria-label="Whirl"
          aria-activedescendant={active}
          onPointerMove={(e) => move(...toUnits(e))}
          onPointerLeave={leave}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            stopDwell();
            dispatch({ type: "press", hit: hitAt(latest.current, ...toUnits(e)) });
          }}
          onPointerUp={() => dispatch({ type: "release" })}
          onWheel={(e) => dispatch({ type: "spin", delta: e.deltaY })}
          onContextMenu={(e) => e.preventDefault()}
        >
          <svg viewBox={`0 0 ${SIZE} ${SIZE}`} role="presentation">
            <circle className="disc" cx={C} cy={C} r={R} />
            {!model.waiting && !note && (
              <g key={state.set} className={turn ? spin : undefined}>
                {sectors.map(({ id, ...sector }) => (
                  <Sector
                    key={id}
                    id={id}
                    {...sector}
                    r0={HUB + 4}
                    r1={R}
                    gap={items.length > 1 ? 1.5 : 0}
                  />
                ))}
                {GROOVES.map((i) => (
                  <circle key={i} className="groove" cx={C} cy={C} r={HUB + ((R - HUB) * i) / 9} />
                ))}
                {kids.map(({ id, ...sector }) => (
                  <Sector key={id} id={id} {...sector} r0={G} r1={OUTER} gap={5} />
                ))}
              </g>
            )}
            <circle className="rim" cx={C} cy={C} r={R} />
            {note ? (
              <foreignObject
                x={C - NOTE_SIDE / 2}
                y={C - NOTE_SIDE / 2}
                width={NOTE_SIDE}
                height={NOTE_SIDE}
              >
                <div className="note">
                  <output>{note.text}</output>
                  {note.undo && (
                    <button
                      ref={undoButton}
                      type="button"
                      className="undo"
                      // The wheel under it must not read the press as a hub press.
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={() => ipc.undoLast().catch(ignore)}
                    >
                      Undo
                    </button>
                  )}
                </div>
              </foreignObject>
            ) : (
              <>
                <circle className="hub" cx={C} cy={C} r={HUB} />
                {holding && (
                  <circle
                    className="hold"
                    cx={C}
                    cy={C}
                    r={HUB - 6}
                    pathLength={1}
                    transform={`rotate(-90 ${C} ${C})`}
                  />
                )}
                {state.progress !== null && (
                  <circle
                    className="progress"
                    cx={C}
                    cy={C}
                    r={HUB - 6}
                    pathLength={1}
                    strokeDashoffset={1 - state.progress}
                    transform={`rotate(-90 ${C} ${C})`}
                  />
                )}
                <text className="hub-top" x={C} y={C - 16}>
                  {clip(top, 14)}
                </text>
                <text className="hub-middle" x={C} y={C + 6}>
                  {clip(middle, 11)}
                </text>
                <text className="hub-low" x={C} y={C + 27}>
                  {low}
                </text>
              </>
            )}
          </svg>
        </div>
      )}
      <output className="sr-only" aria-live="polite">
        {model && !note ? (detail ? `${middle}, ${detail}` : middle) : ""}
      </output>
    </>
  );
}
