// Wheel window commands and events.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ItemRef, ViewItem, WheelModel } from "./types";

export const wheelMounted = () => invoke<void>("wheel_mounted");
export const painted = (session: number) => invoke<void>("painted", { session });
export const closeWheel = (session: number, idle = false) =>
  invoke<void>("close_wheel", { session, idle });
export const setRing = (session: number, open: boolean) =>
  invoke<void>("set_ring", { session, open });
export const activate = (session: number, item: ItemRef) =>
  invoke<void>("activate", { session, item });
export const beginHold = (session: number, item: ItemRef) =>
  invoke<void>("begin_hold", { session, item });
export const cancelHold = () => invoke<void>("cancel_hold");
export const ringChildren = (session: number, item: ItemRef) =>
  invoke<ViewItem[]>("ring_children", { session, item });
export const cancelConvert = () => invoke<void>("cancel_convert");
export const undoLast = () => invoke<void>("undo_last");

/** Wheel units, 0..520. */
export type Point = { x: number; y: number };

function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => handler(e.payload));
}

export const onModel = (handler: (model: WheelModel) => void) => on("wheel://model", handler);
export const onClosed = (handler: () => void) => on("wheel://closed", handler);
export const onDrag = (handler: (point: Point) => void) => on("wheel://drag", handler);
export const onDrop = (handler: (point: Point) => void) => on("wheel://drop", handler);
export const onLeave = (handler: () => void) => on("wheel://leave", handler);
export const onProgress = (handler: (progress: { fraction: number }) => void) =>
  on("wheel://progress", handler);
