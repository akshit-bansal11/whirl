import type {
  Action,
  Config,
  ConvertSource,
  SetDef,
  Slot,
  SystemCommand,
  TextOp,
} from "../lib/types";

export const SLOT_INDICES: readonly number[] = [0, 1, 2, 3, 4, 5, 6, 7];

export type OptionItem<T extends string> = { value: T; label: string };

export const ACTION_OPTIONS: readonly OptionItem<Action["kind"]>[] = [
  { value: "open", label: "Open" },
  { value: "run", label: "Run" },
  { value: "system", label: "System" },
  { value: "switch", label: "Switch" },
  { value: "paste", label: "Paste" },
  { value: "snip", label: "Snip" },
  { value: "keys", label: "Keys" },
  { value: "text", label: "Text" },
  { value: "convert", label: "Convert" },
  { value: "combo", label: "Combo" },
];

export const COMBO_ACTION_OPTIONS: readonly OptionItem<Action["kind"]>[] = ACTION_OPTIONS.filter(
  (opt) => opt.value !== "combo" && opt.value !== "convert" && opt.value !== "text",
);

export const SYSTEM_COMMANDS: readonly OptionItem<SystemCommand>[] = [
  { value: "lock", label: "Lock" },
  { value: "sleep", label: "Sleep" },
  { value: "restart", label: "Restart" },
  { value: "shutDown", label: "Shut down" },
  { value: "darkMode", label: "Dark mode" },
  { value: "mute", label: "Mute" },
  { value: "playPause", label: "Play / Pause" },
  { value: "nextTrack", label: "Next track" },
  { value: "previousTrack", label: "Previous track" },
  { value: "wifi", label: "Wi-Fi" },
  { value: "clearClipboardHistory", label: "Clear clipboard history" },
  { value: "whirlSettings", label: "Whirl settings" },
];

export const TEXT_OPS: readonly OptionItem<TextOp>[] = [
  { value: "search", label: "Search" },
  { value: "copy", label: "Copy" },
  { value: "upper", label: "Uppercase" },
  { value: "lower", label: "Lowercase" },
  { value: "title", label: "Title case" },
  { value: "kebab", label: "Kebab case" },
  { value: "count", label: "Count" },
];

export const CONVERT_SOURCES: readonly OptionItem<ConvertSource>[] = [
  { value: "pick", label: "Pick file" },
  { value: "lastDownload", label: "Last download" },
  { value: "clipboardFiles", label: "Clipboard files" },
];

export type SlotType = "empty" | "action" | "ring" | "openWindows";

export const SLOT_TYPE_OPTIONS: readonly OptionItem<SlotType>[] = [
  { value: "empty", label: "Empty" },
  { value: "action", label: "Action" },
  { value: "ring", label: "Ring" },
  { value: "openWindows", label: "Open windows" },
];

const KEY_CAPS: Record<string, string> = {
  Super: "Win",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
};

/** The stored shortcut ("Alt+KeyQ") as printed on the keys ("Alt+Q"). Display only. */
export function shortcutLabel(stored: string): string {
  return stored
    .split("+")
    .map((part) => KEY_CAPS[part] ?? part.replace(/^(Key|Digit)(?=.$)/, ""))
    .join("+");
}

/** An icon's stored name ("LayoutGrid") in plain words ("Layout grid"). Display only. */
export function iconLabel(name: string): string {
  const words = name
    .replace(/\d+$/, "")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function findByValue<T extends string>(
  options: readonly OptionItem<T>[],
  raw: string,
): T | undefined {
  return options.find((opt) => opt.value === raw)?.value;
}

export function defaultAction(kind: Action["kind"]): Action {
  switch (kind) {
    case "open":
      return { kind: "open", target: "" };
    case "run":
      return { kind: "run", command: "" };
    case "system":
      return { kind: "system", command: "lock" };
    case "switch":
      return { kind: "switch", exe: "" };
    case "paste":
      return { kind: "paste", text: "" };
    case "snip":
      return { kind: "snip" };
    case "keys":
      return { kind: "keys", keys: "" };
    case "text":
      return { kind: "text", op: "search" };
    case "convert":
      return { kind: "convert", source: "pick" };
    case "combo":
      return {
        kind: "combo",
        steps: [
          { kind: "open", target: "" },
          { kind: "open", target: "" },
        ],
      };
  }
}

export function findWheel(config: Config, setId: string): SetDef | null {
  const set = config.sets.find((item) => item.id === setId);
  if (set) return set;
  if (config.text.id === setId) return config.text;
  const app = config.apps.find((item) => item.set.id === setId);
  return app ? app.set : null;
}

export function isAppWheel(config: Config, setId: string): boolean {
  return config.apps.some((item) => item.set.id === setId);
}

export function wheelDisplayName(config: Config, setId: string): string {
  if (config.text.id === setId) return "Selected text";
  const app = config.apps.find((item) => item.set.id === setId);
  if (app) return app.exe;
  const set = config.sets.find((item) => item.id === setId);
  return set?.name ?? "";
}

export function canRemoveWheel(config: Config, setId: string): boolean {
  if (config.text.id === setId) return false;
  if (isAppWheel(config, setId)) return true;
  if (config.sets.some((item) => item.id === setId)) return config.sets.length > 1;
  return false;
}

export function renameWheelInConfig(config: Config, setId: string, name: string): Config {
  const setIndex = config.sets.findIndex((item) => item.id === setId);
  if (setIndex !== -1) {
    const current = config.sets[setIndex];
    if (!current || current.name === name) return config;
    const sets = config.sets.map((item, idx) => (idx === setIndex ? { ...item, name } : item));
    return { ...config, sets };
  }
  if (config.text.id === setId) {
    return config.text.name === name ? config : { ...config, text: { ...config.text, name } };
  }
  const appIndex = config.apps.findIndex((item) => item.set.id === setId);
  if (appIndex === -1) return config;
  const currentApp = config.apps[appIndex];
  if (!currentApp || currentApp.set.name === name) return config;
  const apps = config.apps.map((item, idx) =>
    idx === appIndex ? { ...item, set: { ...item.set, name } } : item,
  );
  return { ...config, apps };
}

export function slotTypeOf(slot: Slot | null): SlotType {
  if (slot === null) return "empty";
  if (slot.body === "openWindows") return "openWindows";
  if ("ring" in slot.body) return "ring";
  return "action";
}

export function toErrors(err: unknown): string[] {
  if (Array.isArray(err)) {
    const items: string[] = [];
    for (const entry of err) {
      const text = typeof entry === "string" ? entry : String(entry);
      if (text) items.push(text);
    }
    return items.length > 0 ? items : ["Unknown error."];
  }
  if (typeof err === "string") return err ? [err] : ["Unknown error."];
  if (err instanceof Error) return err.message ? [err.message] : ["Unknown error."];
  return ["Unknown error."];
}
