import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import type { FileeStatus } from "../lib/settings-ipc";
import { shortcutLabel } from "./config-helpers";

type GeneralTabProps = {
  hotkey: string;
  autostart: boolean;
  autostartBusy: boolean;
  autostartError: string | null;
  filee: FileeStatus | null;
  fileeInstalling: boolean;
  fileeError: string | null;
  resetting: boolean;
  resetError: string | null;
  onHotkeyChange: (hotkey: string) => void;
  onAutostartChange: (on: boolean) => void;
  onInstallFilee: () => void;
  onConfirmReset: () => Promise<boolean>;
  onClearResetError: () => void;
};

// The same rule as `is_editing_shortcut` in the config validation.
const EDITING = "That shortcut is used everywhere for editing. Pick another.";
const EDITING_CODES = new Set(["KeyA", "KeyC", "KeyS", "KeyV", "KeyX", "KeyY", "KeyZ"]);

const MODIFIER_KEYS = new Set([
  "Control",
  "Alt",
  "Shift",
  "Meta",
  "AltGraph",
  "OS",
  "Super",
  "Hyper",
]);

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

export function GeneralTab({
  hotkey,
  autostart,
  autostartBusy,
  autostartError,
  filee,
  fileeInstalling,
  fileeError,
  resetting,
  resetError,
  onHotkeyChange,
  onAutostartChange,
  onInstallFilee,
  onConfirmReset,
  onClearResetError,
}: GeneralTabProps) {
  const shortcutId = useId();
  const autostartId = useId();
  const dialogTitleId = useId();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [refused, setRefused] = useState(false);

  // Opened after the render that drops `hidden`, so the dialog can take focus.
  useEffect(() => {
    if (confirmOpen) dialogRef.current?.showModal();
  }, [confirmOpen]);

  function closeDialog() {
    dialogRef.current?.close();
    setConfirmOpen(false);
  }

  function handleShortcutKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Tab") return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      e.currentTarget.blur();
      return;
    }
    const mods: string[] = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push("Super");
    if (mods.length === 0) return;
    if (MODIFIER_KEYS.has(e.key) || MODIFIER_CODES.has(e.code) || !e.code) return;
    const only = (mod: string) => mods.length === 1 && mods[0] === mod;
    // Left alone, so that it reaches Undo.
    if (only("Ctrl") && e.code === "KeyZ") return;
    e.preventDefault();
    e.stopPropagation();
    const editing = only("Shift") || (only("Ctrl") && EDITING_CODES.has(e.code));
    setRefused(editing);
    if (!editing) onHotkeyChange(`${mods.join("+")}+${e.code}`);
  }

  const fileeText = filee?.path
    ? filee.version
      ? `Filee: ${filee.version} at ${filee.path}`
      : `Filee: installed at ${filee.path}`
    : "Filee: not installed";

  return (
    <div className="general-layout">
      <section className="general-card">
        <div className="field-row">
          <label htmlFor={shortcutId}>Shortcut</label>
          <input
            id={shortcutId}
            type="text"
            readOnly={true}
            value={shortcutLabel(hotkey)}
            onKeyDown={handleShortcutKeyDown}
          />
          <p className="hint">Press a modifier with a key to set it, or Escape to leave.</p>
          {refused && (
            <p className="inline-error" role="alert">
              {EDITING}
            </p>
          )}
        </div>

        <div className="checkbox-row">
          <input
            id={autostartId}
            type="checkbox"
            checked={autostart}
            disabled={autostartBusy}
            onChange={(e) => onAutostartChange(e.target.checked)}
          />
          <label htmlFor={autostartId}>Start with Windows</label>
        </div>
        {autostartError && (
          <p className="inline-error" role="alert">
            {autostartError}
          </p>
        )}
      </section>

      <section className="general-card">
        <p className="filee-status">{fileeText}</p>
        <div>
          <button type="button" disabled={fileeInstalling} onClick={onInstallFilee}>
            Install Filee
          </button>
        </div>
        {fileeError && (
          <p className="inline-error" role="alert">
            {fileeError}
          </p>
        )}
      </section>

      <section className="general-card">
        <div>
          <button
            type="button"
            onClick={() => {
              onClearResetError();
              setConfirmOpen(true);
            }}
          >
            Reset to defaults
          </button>
        </div>
      </section>

      <dialog
        ref={dialogRef}
        hidden={!confirmOpen}
        className="reset-dialog"
        aria-labelledby={dialogTitleId}
        onClose={() => setConfirmOpen(false)}
      >
        <h2 id={dialogTitleId}>Reset to defaults</h2>
        <p>Reset all wheels and shortcuts to their default settings? You can undo this change.</p>
        {resetError && (
          <p className="inline-error" role="alert">
            {resetError}
          </p>
        )}
        <div className="dialog-actions">
          <button
            type="button"
            className="danger-btn"
            disabled={resetting}
            onClick={() => {
              void onConfirmReset().then((ok) => {
                if (ok) closeDialog();
              });
            }}
          >
            Reset
          </button>
          <button type="button" disabled={resetting} onClick={closeDialog}>
            Cancel
          </button>
        </div>
      </dialog>
    </div>
  );
}
