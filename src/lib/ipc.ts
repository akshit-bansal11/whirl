import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { WheelModel } from "./types";

export function wheelMounted(): Promise<void> {
  return invoke("wheel_mounted");
}

export function painted(session: number): Promise<void> {
  return invoke("painted", { session });
}

export function closeWheel(session: number): Promise<void> {
  return invoke("close_wheel", { session });
}

export function onModel(handler: (model: WheelModel) => void): Promise<UnlistenFn> {
  return listen<WheelModel>("wheel://model", (event) => handler(event.payload));
}

export function onClosed(handler: () => void): Promise<UnlistenFn> {
  return listen("wheel://closed", () => handler());
}
