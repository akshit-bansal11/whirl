import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Config } from "./types";

export type ConfigSnapshot = { config: Config; problem: string | null };
export type AppEntry = { name: string; target: string };
export type FileeStatus = { path: string | null; version: string | null };

export const getConfig = () => invoke<ConfigSnapshot>("get_config");
export const saveConfig = (config: Config) => invoke<void>("save_config", { config });
export const defaultConfig = () => invoke<Config>("default_config");
export const listApps = () => invoke<AppEntry[]>("list_apps");
export const getAutostart = () => invoke<boolean>("get_autostart");
export const setAutostart = (on: boolean) => invoke<void>("set_autostart", { on });
export const fileeStatus = () => invoke<FileeStatus>("filee_status");
export const installFilee = () => invoke<void>("install_filee");
// The window was asked for again while open.
export const onSettingsFocus = (heard: () => void) => listen("settings://focus", heard);
// The window wants to close; it waits for `closeSettings` for a moment.
export const onSettingsClose = (heard: () => void) => listen("settings://close", heard);
export const closeSettings = () => invoke<void>("close_settings");
