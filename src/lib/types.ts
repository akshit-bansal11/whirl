// Mirrors crates/core/src/view.rs and the config schema.
export type Mode = "hotkey" | "drag";
export type Note = { text: string; undo: boolean };
export type ViewItem = {
  label: string;
  icon: string;
  hold: boolean;
  lazy: boolean;
  children: ViewItem[] | null;
  defaultChild: number | null;
  /** A longer line for the highlighted item, such as a window title. */
  detail?: string;
};
export type ViewSet = { id: string; name: string; slots: (ViewItem | null)[] };
export type WheelModel = {
  session: number;
  mode: Mode;
  title: string;
  waiting: boolean;
  sets: ViewSet[];
  activeSet: number;
  note: Note | null;
};
export type ItemRef = { set: string; slot: number; child: number | null };

// Config, used by settings only.
export type SystemCommand =
  | "lock"
  | "sleep"
  | "restart"
  | "shutDown"
  | "darkMode"
  | "mute"
  | "playPause"
  | "nextTrack"
  | "previousTrack"
  | "wifi"
  | "clearClipboardHistory"
  | "whirlSettings";
export type TextOp = "search" | "copy" | "upper" | "lower" | "title" | "kebab" | "count";
export type ConvertSource = "pick" | "lastDownload" | "clipboardFiles";
export type Action =
  | { kind: "open"; target: string }
  | { kind: "run"; command: string }
  | { kind: "system"; command: SystemCommand }
  | { kind: "switch"; exe: string }
  | { kind: "paste"; text: string }
  | { kind: "snip" }
  | { kind: "keys"; keys: string }
  | { kind: "text"; op: TextOp }
  | { kind: "convert"; source: ConvertSource }
  | { kind: "combo"; steps: Action[] };
export type Child = { id: string; label: string; icon: string; action: Action };
export type Body = { action: Action } | { ring: Child[] } | "openWindows";
export type Slot = { id: string; label: string; icon: string; body: Body };
export type SetDef = { id: string; name: string; slots: (Slot | null)[] };
export type Config = {
  version: number;
  hotkey: string;
  sets: SetDef[];
  text: SetDef;
  apps: { exe: string; set: SetDef }[];
};
