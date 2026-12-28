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
