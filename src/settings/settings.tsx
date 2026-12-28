import { type KeyboardEvent, useCallback, useEffect, useRef, useState } from "react";
import {
  type AppEntry,
  closeSettings,
  defaultConfig,
  type FileeStatus,
  fileeStatus,
  getAutostart,
  getConfig,
  installFilee,
  listApps,
  onSettingsClose,
  onSettingsFocus,
  saveConfig,
  setAutostart,
} from "../lib/settings-ipc";
import type { Config } from "../lib/types";
import { findWheel, toErrors } from "./config-helpers";
import { apply, type Change, type EditorState, start, undo } from "./editor-state";
import { GeneralTab } from "./general-tab";
import { WheelsTab } from "./wheels-tab";

const AUTOSAVE_MS = 400;
// The exact text `save_config` answers with when the file is not what the page loaded.
const CHANGED = "config.json was changed outside Whirl. Reload to continue.";
const ignore = () => {};
const TAB_NAV_KEYS = new Set(["ArrowLeft", "ArrowRight", "Home", "End"]);

type TabId = "wheels" | "general";

type SaveStatus =
  | { kind: "idle" }
  | { kind: "saving" }
  | { kind: "saved" }
  | { kind: "error"; errors: { id: string; text: string }[] };

function renderStatus(status: SaveStatus, reload: () => void) {
  switch (status.kind) {
    case "idle":
      return null;
    case "saving":
      return "Saving";
    case "saved":
      return "Saved";
    case "error":
      return status.errors.map((err) => (
        <span key={err.id} className="status-error-line">
          {err.text}
          {err.text === CHANGED && (
            <button type="button" onClick={reload}>
              Reload
            </button>
          )}
        </span>
      ));
  }
}

export function Settings() {
  const [loadState, setLoadState] = useState<"loading" | "error" | "ready">("loading");
  const [loadError, setLoadError] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [editor, setEditor] = useState<EditorState | null>(null);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [autostart, setAutostartValue] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [autostartError, setAutostartError] = useState<string | null>(null);
  const [filee, setFilee] = useState<FileeStatus | null>(null);
  const [fileeInstalling, setFileeInstalling] = useState(false);
  const [fileeError, setFileeError] = useState<string | null>(null);
  const [resetting, setResetting] = useState(false);
  const [resetError, setResetError] = useState<string | null>(null);
  const [tab, setTab] = useState<TabId>("wheels");
  const [selectedWheelId, setSelectedWheelId] = useState("");
  const [selectedSlot, setSelectedSlot] = useState(0);
  const [saveStatus, setSaveStatus] = useState<SaveStatus>({ kind: "idle" });

  const editorRef = useRef<EditorState | null>(null);
  const mountedRef = useRef(true);
  const timerRef = useRef<number | null>(null);
  const draftSeqRef = useRef(0);
  const saveSeqRef = useRef(0);
  const loadSeqRef = useRef(0);
  // An edit that is not in the file, because it is waiting, being written or was refused.
  const unsavedRef = useRef(false);
  // The save that is waiting for its timer, and the last one sent.
  const pendingRef = useRef<(() => void) | null>(null);
  const sentRef = useRef<Promise<void>>(Promise.resolve());
  const wheelsTabRef = useRef<HTMLButtonElement>(null);
  const generalTabRef = useRef<HTMLButtonElement>(null);

  const clearSaveTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    pendingRef.current = null;
  }, []);

  const scheduleAutosave = useCallback(
    (draft: Config, seq: number) => {
      clearSaveTimer();
      unsavedRef.current = true;
      setSaveStatus({ kind: "idle" });
      const write = () => {
        clearSaveTimer();
        saveSeqRef.current += 1;
        const thisSave = saveSeqRef.current;
        const isOutdated = () =>
          !mountedRef.current || thisSave !== saveSeqRef.current || seq !== draftSeqRef.current;
        setSaveStatus({ kind: "saving" });
        sentRef.current = saveConfig(draft)
          .then(() => {
            if (isOutdated()) return;
            unsavedRef.current = false;
            setProblem(null);
            setSaveStatus({ kind: "saved" });
          })
          .catch((err: unknown) => {
            if (isOutdated()) return;
            const errors = toErrors(err).map((text, index) => ({
              id: `${thisSave}-${index}`,
              text,
            }));
            setSaveStatus({ kind: "error", errors });
          });
      };
      pendingRef.current = write;
      timerRef.current = window.setTimeout(write, AUTOSAVE_MS);
    },
    [clearSaveTimer],
  );

  const load = useCallback(() => {
    clearSaveTimer();
    loadSeqRef.current += 1;
    const thisLoad = loadSeqRef.current;
    saveSeqRef.current += 1;
    draftSeqRef.current = 0;
    unsavedRef.current = false;
    editorRef.current = null;
    setEditor(null);
    setLoadState("loading");
    setLoadError("");
    setProblem(null);
    setSaveStatus({ kind: "idle" });

    void Promise.allSettled([getConfig(), listApps(), getAutostart(), fileeStatus()]).then(
      ([configRes, appsRes, autostartRes, fileeRes]) => {
        if (!mountedRef.current || thisLoad !== loadSeqRef.current) return;
        if (configRes.status === "rejected") {
          setLoadState("error");
          setLoadError(toErrors(configRes.reason).join(" "));
          return;
        }
        const snapshot = configRes.value;
        const initial = start(snapshot.config);
        editorRef.current = initial;
        setEditor(initial);
        setProblem(snapshot.problem);
        setSelectedWheelId(snapshot.config.sets[0]?.id ?? snapshot.config.text.id);
        setSelectedSlot(0);
        setApps(appsRes.status === "fulfilled" ? appsRes.value : []);
        setAutostartValue(autostartRes.status === "fulfilled" ? autostartRes.value : false);
        setFilee(fileeRes.status === "fulfilled" ? fileeRes.value : null);
        setLoadState("ready");
      },
    );
  }, [clearSaveTimer]);

  useEffect(() => {
    mountedRef.current = true;
    load();
    return () => {
      mountedRef.current = false;
      clearSaveTimer();
    };
  }, [load, clearSaveTimer]);

  useEffect(() => {
    const off = onSettingsFocus(() => {
      if (!unsavedRef.current) load();
    });
    off.catch(ignore);
    return () => {
      off.then((stop) => stop()).catch(ignore);
    };
  }, [load]);

  useEffect(() => {
    const off = onSettingsClose(() => {
      pendingRef.current?.();
      sentRef.current.then(closeSettings).catch(ignore);
    });
    off.catch(ignore);
    return () => {
      off.then((stop) => stop()).catch(ignore);
    };
  }, []);

  const applyChange = useCallback(
    (change: Change, tag: string | null = null): Config => {
      const current = editorRef.current;
      if (!current) throw new Error("Editor state is not ready");
      const next = apply(current, change, tag);
      if (next === current) return current.draft;
      editorRef.current = next;
      setEditor(next);
      draftSeqRef.current += 1;
      scheduleAutosave(next.draft, draftSeqRef.current);
      return next.draft;
    },
    [scheduleAutosave],
  );

  const handleUndo = useCallback(() => {
    const current = editorRef.current;
    if (!current) return;
    const next = undo(current);
    if (next === current) return;
    editorRef.current = next;
    setEditor(next);
    draftSeqRef.current += 1;
    scheduleAutosave(next.draft, draftSeqRef.current);
  }, [scheduleAutosave]);

  useEffect(() => {
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      if (
        e.defaultPrevented ||
        !e.ctrlKey ||
        e.shiftKey ||
        e.altKey ||
        e.metaKey ||
        e.key.toLowerCase() !== "z"
      ) {
        return;
      }
      if (!editorRef.current) return;
      e.preventDefault();
      handleUndo();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleUndo]);

  useEffect(() => {
    if (!editor) return;
    if (!findWheel(editor.draft, selectedWheelId)) {
      setSelectedWheelId(editor.draft.sets[0]?.id ?? editor.draft.text.id);
    }
  }, [editor, selectedWheelId]);

  async function handleAutostartChange(next: boolean) {
    const previous = autostart;
    setAutostartValue(next);
    setAutostartBusy(true);
    setAutostartError(null);
    try {
      await setAutostart(next);
    } catch (err: unknown) {
      if (!mountedRef.current) return;
      setAutostartValue(previous);
      setAutostartError(toErrors(err).join(" "));
    } finally {
      if (mountedRef.current) setAutostartBusy(false);
    }
  }

  async function handleInstallFilee() {
    setFileeInstalling(true);
    setFileeError(null);
    try {
      await installFilee();
      const status = await fileeStatus();
      if (mountedRef.current) setFilee(status);
    } catch (err: unknown) {
      if (mountedRef.current) setFileeError(toErrors(err).join(" "));
    } finally {
      if (mountedRef.current) setFileeInstalling(false);
    }
  }

  async function handleConfirmReset(): Promise<boolean> {
    setResetting(true);
    setResetError(null);
    try {
      const defaults = await defaultConfig();
      if (!mountedRef.current) return false;
      applyChange(() => defaults);
      return true;
    } catch (err: unknown) {
      if (mountedRef.current) setResetError(toErrors(err).join(" "));
      return false;
    } finally {
      if (mountedRef.current) setResetting(false);
    }
  }

  function handleTabKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!TAB_NAV_KEYS.has(e.key)) return;
    e.preventDefault();
    const nextTab: TabId =
      e.key === "Home"
        ? "wheels"
        : e.key === "End"
          ? "general"
          : tab === "wheels"
            ? "general"
            : "wheels";
    setTab(nextTab);
    if (nextTab === "wheels") wheelsTabRef.current?.focus();
    else generalTabRef.current?.focus();
  }

  if (loadState === "loading") {
    return (
      <main className="settings-fatal">
        <p>Loading settings...</p>
      </main>
    );
  }

  if (loadState === "error" || !editor) {
    return (
      <main className="settings-fatal">
        <div className="fatal-box" role="alert">
          <p>Settings could not be loaded.</p>
          {loadError && <p className="fatal-detail">{loadError}</p>}
        </div>
        <button type="button" onClick={load}>
          Retry
        </button>
      </main>
    );
  }

  return (
    <div className="settings-shell">
      <div className="settings-top">
        <header className="settings-header">
          <div className="header-left">
            <h1>Whirl settings</h1>
            <div
              role="tablist"
              aria-label="Settings sections"
              className="tablist"
              onKeyDown={handleTabKeyDown}
            >
              <button
                ref={wheelsTabRef}
                id="tab-wheels"
                type="button"
                role="tab"
                aria-selected={tab === "wheels"}
                aria-controls="panel-wheels"
                tabIndex={tab === "wheels" ? 0 : -1}
                onClick={() => setTab("wheels")}
              >
                Wheels
              </button>
              <button
                ref={generalTabRef}
                id="tab-general"
                type="button"
                role="tab"
                aria-selected={tab === "general"}
                aria-controls="panel-general"
                tabIndex={tab === "general" ? 0 : -1}
                onClick={() => setTab("general")}
              >
                General
              </button>
            </div>
          </div>

          <div className="header-right">
            <p role="status" className={`save-status status-${saveStatus.kind}`}>
              {renderStatus(saveStatus, load)}
            </p>
            <button type="button" disabled={editor.past.length === 0} onClick={handleUndo}>
              Undo
            </button>
          </div>
        </header>

        {problem && (
          <div className="problem-banner" role="alert">
            {problem}
          </div>
        )}
      </div>

      <main className="settings-main">
        {tab === "wheels" ? (
          <section
            id="panel-wheels"
            role="tabpanel"
            aria-labelledby="tab-wheels"
            className="tabpanel"
          >
            <WheelsTab
              config={editor.draft}
              apps={apps}
              selectedWheelId={selectedWheelId}
              selectedSlot={selectedSlot}
              onSelectWheel={setSelectedWheelId}
              onSelectSlot={setSelectedSlot}
              onApply={applyChange}
            />
          </section>
        ) : (
          <section
            id="panel-general"
            role="tabpanel"
            aria-labelledby="tab-general"
            className="tabpanel"
          >
            <GeneralTab
              hotkey={editor.draft.hotkey}
              autostart={autostart}
              autostartBusy={autostartBusy}
              autostartError={autostartError}
              filee={filee}
              fileeInstalling={fileeInstalling}
              fileeError={fileeError}
              resetting={resetting}
              resetError={resetError}
              onHotkeyChange={(hotkey) =>
                applyChange((c) => (c.hotkey === hotkey ? c : { ...c, hotkey }))
              }
              onAutostartChange={(next) => {
                void handleAutostartChange(next);
              }}
              onInstallFilee={() => {
                void handleInstallFilee();
              }}
              onConfirmReset={handleConfirmReset}
              onClearResetError={() => setResetError(null)}
            />
          </section>
        )}
      </main>
    </div>
  );
}
