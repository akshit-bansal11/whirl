import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppEntry, FileeStatus } from "../lib/settings-ipc";
import type { Config } from "../lib/types";
import { Settings } from "./settings";

const ipcMocks = vi.hoisted(() => ({
  getConfig: vi.fn<() => Promise<{ config: Config; problem: string | null }>>(),
  saveConfig: vi.fn<(config: Config) => Promise<void>>(),
  defaultConfig: vi.fn<() => Promise<Config>>(),
  listApps: vi.fn<() => Promise<AppEntry[]>>(),
  getAutostart: vi.fn<() => Promise<boolean>>(),
  setAutostart: vi.fn<(on: boolean) => Promise<void>>(),
  fileeStatus: vi.fn<() => Promise<FileeStatus>>(),
  installFilee: vi.fn<() => Promise<void>>(),
  onSettingsFocus: vi.fn<(heard: () => void) => Promise<() => void>>(),
  onSettingsClose: vi.fn<(heard: () => void) => Promise<() => void>>(),
  closeSettings: vi.fn<() => Promise<void>>(),
}));

vi.mock("../lib/settings-ipc", () => ipcMocks);

function makeConfig(): Config {
  return {
    version: 1,
    hotkey: "Alt+KeyQ",
    sets: [
      {
        id: "set-1",
        name: "Main",
        slots: [
          {
            id: "slot-apps",
            label: "Apps",
            icon: "LayoutGrid",
            body: {
              ring: [
                {
                  id: "child-1",
                  label: "Notepad",
                  icon: "StickyNote",
                  action: { kind: "open", target: "C:\\Windows\\notepad.exe" },
                },
                {
                  id: "child-2",
                  label: "Calc",
                  icon: "Calculator",
                  action: { kind: "run", command: "calc" },
                },
              ],
            },
          },
          {
            id: "slot-snip",
            label: "Snip",
            icon: "Scan",
            body: { action: { kind: "snip" } },
          },
          null,
          null,
          null,
          null,
          null,
          null,
        ],
      },
      {
        id: "set-2",
        name: "Work",
        slots: [null, null, null, null, null, null, null, null],
      },
    ],
    text: {
      id: "text-set",
      name: "Text",
      slots: [
        {
          id: "text-slot-1",
          label: "Upper",
          icon: "CaseUpper",
          body: { action: { kind: "text", op: "upper" } },
        },
        null,
        null,
        null,
        null,
        null,
        null,
        null,
      ],
    },
    apps: [
      {
        exe: "code.exe",
        set: {
          id: "app-code",
          name: "Code",
          slots: [null, null, null, null, null, null, null, null],
        },
      },
    ],
  };
}

function makeDefaultConfig(): Config {
  return {
    version: 1,
    hotkey: "Ctrl+Space",
    sets: [
      {
        id: "default-set",
        name: "Default",
        slots: [
          {
            id: "default-slot-1",
            label: "Files",
            icon: "Folder",
            body: { action: { kind: "open", target: "explorer.exe" } },
          },
          null,
          null,
          null,
          null,
          null,
          null,
          null,
        ],
      },
    ],
    text: {
      id: "text-set",
      name: "Text",
      slots: [null, null, null, null, null, null, null, null],
    },
    apps: [],
  };
}

function asInput(el: HTMLElement): HTMLInputElement {
  if (!(el instanceof HTMLInputElement)) {
    throw new Error("Expected HTMLInputElement");
  }
  return el;
}

function asSelect(el: HTMLElement): HTMLSelectElement {
  if (!(el instanceof HTMLSelectElement)) {
    throw new Error("Expected HTMLSelectElement");
  }
  return el;
}

function asTextArea(el: HTMLElement): HTMLTextAreaElement {
  if (!(el instanceof HTMLTextAreaElement)) {
    throw new Error("Expected HTMLTextAreaElement");
  }
  return el;
}

function asButton(el: HTMLElement): HTMLButtonElement {
  if (!(el instanceof HTMLButtonElement)) {
    throw new Error("Expected HTMLButtonElement");
  }
  return el;
}

describe("Settings", () => {
  beforeEach(() => {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
      this.setAttribute("open", "");
    };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
      this.removeAttribute("open");
    };

    ipcMocks.getConfig.mockReset();
    ipcMocks.saveConfig.mockReset();
    ipcMocks.defaultConfig.mockReset();
    ipcMocks.listApps.mockReset();
    ipcMocks.getAutostart.mockReset();
    ipcMocks.setAutostart.mockReset();
    ipcMocks.fileeStatus.mockReset();
    ipcMocks.installFilee.mockReset();
    ipcMocks.onSettingsFocus.mockReset();
    ipcMocks.onSettingsFocus.mockResolvedValue(() => {});
    ipcMocks.onSettingsClose.mockReset();
    ipcMocks.onSettingsClose.mockResolvedValue(() => {});
    ipcMocks.closeSettings.mockReset();
    ipcMocks.closeSettings.mockResolvedValue(undefined);

    ipcMocks.getConfig.mockResolvedValue({ config: makeConfig(), problem: null });
    ipcMocks.saveConfig.mockResolvedValue(undefined);
    ipcMocks.defaultConfig.mockResolvedValue(makeDefaultConfig());
    ipcMocks.listApps.mockResolvedValue([
      { name: "Notepad", target: "C:\\Windows\\notepad.exe" },
      { name: "Terminal", target: "wt.exe" },
    ]);
    ipcMocks.getAutostart.mockResolvedValue(false);
    ipcMocks.setAutostart.mockResolvedValue(undefined);
    ipcMocks.fileeStatus.mockResolvedValue({ path: null, version: null });
    ipcMocks.installFilee.mockResolvedValue(undefined);
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
  });

  it("shows load failure message and retries cleanly", async () => {
    ipcMocks.getConfig.mockRejectedValueOnce(new Error("Cannot read config.toml"));
    ipcMocks.getConfig.mockResolvedValueOnce({ config: makeConfig(), problem: null });

    render(<Settings />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Settings could not be loaded.");
    expect(alert.textContent).toContain("Cannot read config.toml");
    expect(screen.queryByRole("tablist")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Retry" }));

    await screen.findByRole("heading", { name: "Whirl settings" });
    expect(ipcMocks.getConfig).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("tablist")).not.toBeNull();
  });

  it("shows the shortcut, icon names and app field in plain words", async () => {
    ipcMocks.getConfig.mockResolvedValue({ config: makeConfig(), problem: null });
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    const option = screen.getAllByRole("option", { name: "Layout grid" })[0];
    expect(option?.getAttribute("value")).toBe("LayoutGrid");
    expect(screen.getByText("Program name, for example notepad.exe")).not.toBeNull();

    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    expect(asInput(screen.getByLabelText("Shortcut")).value).toBe("Alt+Q");
  });

  it("shows load problem in an alert banner", async () => {
    ipcMocks.getConfig.mockResolvedValue({
      config: makeConfig(),
      problem: "Line 4 had an unknown field",
    });

    render(<Settings />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Line 4 had an unknown field");
  });

  it("renders slots reachable and movable by keyboard buttons while keeping focus", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    const slotsList = screen.getByRole("list", { name: "Slots" });
    const rows = within(slotsList).getAllByRole("listitem");
    expect(rows).toHaveLength(8);

    const slot1Btn = screen.getByRole("button", { name: "1. Apps" });
    const slot2Btn = screen.getByRole("button", { name: "2. Snip" });
    expect(slot1Btn.getAttribute("aria-pressed")).toBe("true");
    expect(slot2Btn.getAttribute("aria-pressed")).toBe("false");

    const moveAppsDown = asButton(screen.getByRole("button", { name: "Move Apps down" }));
    moveAppsDown.focus();
    fireEvent.click(moveAppsDown);

    expect(screen.getByRole("button", { name: "1. Snip" })).not.toBeNull();
    const movedAppsBtn = screen.getByRole("button", { name: "2. Apps" });
    expect(movedAppsBtn.getAttribute("aria-pressed")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Move Apps down" }));

    const moveSlot3Up = asButton(screen.getByRole("button", { name: "Move slot 3 up" }));
    moveSlot3Up.focus();
    fireEvent.click(moveSlot3Up);
    expect(screen.getByRole("button", { name: "2. Empty" })).not.toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Move slot 2 up" }));
  });

  it("shows matching fields when changing slot type and action kind", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    fireEvent.click(screen.getByRole("button", { name: "3. Empty" }));
    const editor = screen.getByRole("group", { name: "Slot 3" });
    const typeSelect = asSelect(within(editor).getByLabelText("Type"));
    expect(within(editor).queryByLabelText("Label")).toBeNull();
    expect(within(editor).queryByLabelText("Icon")).toBeNull();

    fireEvent.change(typeSelect, { target: { value: "action" } });
    expect(asInput(within(editor).getByLabelText("Label")).value).toBe("New");
    expect(asSelect(within(editor).getByLabelText("Icon")).value).toBe("Circle");

    const actionSelect = asSelect(within(editor).getByLabelText("Action"));
    expect(actionSelect.value).toBe("open");
    expect(within(editor).getByLabelText("Target")).not.toBeNull();
    const appSelect = asSelect(within(editor).getByLabelText("App"));
    fireEvent.change(appSelect, { target: { value: "wt.exe" } });
    expect(asInput(within(editor).getByLabelText("Target")).value).toBe("wt.exe");

    fireEvent.change(actionSelect, { target: { value: "run" } });
    expect(within(editor).queryByLabelText("Target")).toBeNull();
    expect(within(editor).getByLabelText("Command")).not.toBeNull();

    fireEvent.change(actionSelect, { target: { value: "keys" } });
    expect(within(editor).queryByLabelText("Command")).toBeNull();
    expect(within(editor).getByLabelText("Keys")).not.toBeNull();

    fireEvent.change(actionSelect, { target: { value: "switch" } });
    expect(within(editor).queryByLabelText("Keys")).toBeNull();
    expect(within(editor).getByLabelText("Program")).not.toBeNull();

    fireEvent.change(actionSelect, { target: { value: "paste" } });
    expect(within(editor).queryByLabelText("Program")).toBeNull();
    expect(asTextArea(within(editor).getByLabelText("Text")).tagName).toBe("TEXTAREA");

    fireEvent.change(actionSelect, { target: { value: "system" } });
    expect(within(editor).queryByLabelText("Text")).toBeNull();
    expect(asSelect(within(editor).getByLabelText("System command")).tagName).toBe("SELECT");

    fireEvent.change(actionSelect, { target: { value: "text" } });
    expect(within(editor).queryByLabelText("System command")).toBeNull();
    expect(asSelect(within(editor).getByLabelText("Operation")).tagName).toBe("SELECT");

    fireEvent.change(actionSelect, { target: { value: "convert" } });
    expect(within(editor).queryByLabelText("Operation")).toBeNull();
    expect(asSelect(within(editor).getByLabelText("Source")).tagName).toBe("SELECT");

    fireEvent.change(actionSelect, { target: { value: "snip" } });
    expect(within(editor).queryByLabelText("Source")).toBeNull();
    expect(within(editor).queryByLabelText("Target")).toBeNull();

    fireEvent.change(actionSelect, { target: { value: "combo" } });
    const stepsList = within(editor).getByRole("list", { name: "Combo steps" });
    expect(within(stepsList).getAllByRole("listitem")).toHaveLength(2);
    const stepActionSelects = within(stepsList).getAllByLabelText("Action");
    const firstStepEl = stepActionSelects[0];
    if (!firstStepEl) throw new Error("Expected combo step action select");
    const firstStepAction = asSelect(firstStepEl);
    const optionValues = Array.from(firstStepAction.options).map((o) => o.value);
    expect(optionValues).not.toContain("combo");
    expect(optionValues).not.toContain("convert");
    expect(optionValues).not.toContain("text");

    fireEvent.click(within(editor).getByRole("button", { name: "Add step" }));
    expect(within(stepsList).getAllByRole("listitem")).toHaveLength(3);
    fireEvent.click(within(stepsList).getByRole("button", { name: "Remove step 3" }));
    expect(within(stepsList).getAllByRole("listitem")).toHaveLength(2);

    fireEvent.change(typeSelect, { target: { value: "ring" } });
    const ringList = within(editor).getByRole("list", { name: "Ring items" });
    expect(ringList.children).toHaveLength(1);
    fireEvent.change(within(ringList).getByLabelText("Label"), { target: { value: "Browser" } });
    fireEvent.click(within(editor).getByRole("button", { name: "Add item" }));
    expect(ringList.children).toHaveLength(2);
    expect(within(ringList).getByRole("button", { name: "Move Browser up" })).not.toBeNull();
    expect(within(ringList).getByRole("button", { name: "Move Item up" })).not.toBeNull();
  });

  it("fires autosave once 400 ms after the last change and never saves on load", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    expect(ipcMocks.saveConfig).not.toHaveBeenCalled();

    vi.useFakeTimers();

    const wheelNameInput = asInput(screen.getByLabelText("Wheel name"));
    fireEvent.change(wheelNameInput, { target: { value: "Primary" } });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(250);
    });
    expect(ipcMocks.saveConfig).not.toHaveBeenCalled();

    fireEvent.change(wheelNameInput, { target: { value: "Everything" } });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(399);
    });
    expect(ipcMocks.saveConfig).not.toHaveBeenCalled();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(1);
    });
    expect(ipcMocks.saveConfig).toHaveBeenCalledTimes(1);
    expect(ipcMocks.saveConfig.mock.calls[0]?.[0].sets[0]?.name).toBe("Everything");
    expect(screen.getByRole("status").textContent).toBe("Saved");
  });

  it("ignores results of outdated saves when a newer change is unsaved", async () => {
    let resolveFirst: (() => void) | undefined;
    ipcMocks.saveConfig.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          resolveFirst = resolve;
        }),
    );

    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    vi.useFakeTimers();

    const wheelNameInput = asInput(screen.getByLabelText("Wheel name"));
    fireEvent.change(wheelNameInput, { target: { value: "First" } });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(screen.getByRole("status").textContent).toBe("Saving");

    fireEvent.change(wheelNameInput, { target: { value: "Second" } });
    expect(screen.getByRole("status").textContent).toBe("");

    await act(async () => {
      resolveFirst?.();
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(screen.getByRole("status").textContent).not.toBe("Saved");

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(ipcMocks.saveConfig).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("status").textContent).toBe("Saved");
  });

  it("shows save_config errors and does not show Saved", async () => {
    ipcMocks.saveConfig.mockRejectedValue(["Slot 1 label is invalid", "Duplicate app exe"]);

    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    vi.useFakeTimers();

    const wheelNameInput = asInput(screen.getByLabelText("Wheel name"));
    fireEvent.change(wheelNameInput, { target: { value: "Broken" } });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });

    const status = screen.getByRole("status");
    expect(status.textContent).toContain("Slot 1 label is invalid");
    expect(status.textContent).toContain("Duplicate app exe");
    expect(status.textContent).not.toContain("Saved");
  });

  it("asks before resetting to defaults and restores previous config on Undo", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    const wheelsTab = screen.getByRole("tab", { name: "Wheels" });
    const generalTab = screen.getByRole("tab", { name: "General" });
    wheelsTab.focus();
    fireEvent.keyDown(wheelsTab, { key: "ArrowRight" });
    expect(document.activeElement).toBe(generalTab);
    expect(generalTab.getAttribute("aria-selected")).toBe("true");

    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reset to defaults" }));

    const dialog = screen.getByRole("dialog");
    expect(ipcMocks.defaultConfig).not.toHaveBeenCalled();

    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(ipcMocks.defaultConfig).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Reset to defaults" }));
    const openDialog = screen.getByRole("dialog");
    await act(async () => {
      fireEvent.click(within(openDialog).getByRole("button", { name: "Reset" }));
    });

    expect(ipcMocks.defaultConfig).toHaveBeenCalledTimes(1);
    expect(asInput(screen.getByLabelText("Shortcut")).value).toBe("Ctrl+Space");

    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(asInput(screen.getByLabelText("Shortcut")).value).toBe("Alt+Q");
  });

  it("records shortcuts, toggles autostart, installs Filee, and handles Ctrl+Z", async () => {
    ipcMocks.fileeStatus
      .mockResolvedValueOnce({ path: null, version: null })
      .mockResolvedValueOnce({ path: "C:\\Tools\\filee.exe", version: "1.2" });
    ipcMocks.installFilee.mockRejectedValueOnce("Download failed").mockResolvedValueOnce(undefined);

    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    fireEvent.click(screen.getByRole("tab", { name: "General" }));

    const shortcut = asInput(screen.getByLabelText("Shortcut"));
    expect(shortcut.readOnly).toBe(true);
    shortcut.focus();

    fireEvent.keyDown(shortcut, { key: "q", code: "KeyQ" });
    expect(shortcut.value).toBe("Alt+Q");

    fireEvent.keyDown(shortcut, { key: "Shift", code: "ShiftLeft", shiftKey: true });
    expect(shortcut.value).toBe("Alt+Q");

    fireEvent.keyDown(shortcut, {
      key: " ",
      code: "Space",
      ctrlKey: true,
      altKey: true,
      shiftKey: true,
      metaKey: true,
    });
    expect(shortcut.value).toBe("Ctrl+Alt+Shift+Win+Space");

    const tabEvent = new KeyboardEvent("keydown", {
      key: "Tab",
      code: "Tab",
      bubbles: true,
      cancelable: true,
    });
    shortcut.dispatchEvent(tabEvent);
    expect(tabEvent.defaultPrevented).toBe(false);

    fireEvent.keyDown(shortcut, { key: "Escape", code: "Escape" });
    expect(document.activeElement).not.toBe(shortcut);

    const undoEvent = new KeyboardEvent("keydown", { key: "z", ctrlKey: true, cancelable: true });
    act(() => {
      window.dispatchEvent(undoEvent);
    });
    expect(undoEvent.defaultPrevented).toBe(true);
    expect(asInput(screen.getByLabelText("Shortcut")).value).toBe("Alt+Q");

    const autostart = asInput(screen.getByLabelText("Start with Windows"));
    await act(async () => {
      fireEvent.click(autostart);
    });
    expect(ipcMocks.setAutostart).toHaveBeenCalledWith(true);

    expect(screen.getByText("Filee: not installed")).not.toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Install Filee" }));
    });
    expect(screen.getByRole("alert").textContent).toContain("Download failed");

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Install Filee" }));
    });
    expect(screen.getByText("Filee: 1.2 at C:\\Tools\\filee.exe")).not.toBeNull();
  });

  it("offers Reload when the file changed outside, and reloads on focus when clean", async () => {
    ipcMocks.saveConfig.mockRejectedValueOnce([
      "config.json was changed outside Whirl. Reload to continue.",
    ]);
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    const focus = () => act(async () => ipcMocks.onSettingsFocus.mock.lastCall?.[0]());

    await focus();
    expect(ipcMocks.getConfig).toHaveBeenCalledTimes(2);

    vi.useFakeTimers();
    fireEvent.click(screen.getByRole("button", { name: "Add set" }));
    await focus();
    expect(ipcMocks.getConfig).toHaveBeenCalledTimes(2);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    vi.useRealTimers();

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    });
    expect(ipcMocks.getConfig).toHaveBeenCalledTimes(3);
  });

  it("refuses editing shortcuts and lets Ctrl+Z through to Undo", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    const shortcut = asInput(screen.getByLabelText("Shortcut"));

    fireEvent.keyDown(shortcut, { key: "c", code: "KeyC", ctrlKey: true });
    expect(shortcut.value).toBe("Alt+Q");
    expect(screen.getByRole("alert").textContent).toContain("used everywhere for editing");
    fireEvent.keyDown(shortcut, { key: "Q", code: "KeyQ", shiftKey: true });
    expect(shortcut.value).toBe("Alt+Q");

    fireEvent.keyDown(shortcut, { key: "j", code: "KeyJ", ctrlKey: true });
    expect(shortcut.value).toBe("Ctrl+J");
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.keyDown(shortcut, { key: "z", code: "KeyZ", ctrlKey: true });
    expect(shortcut.value).toBe("Alt+Q");
  });

  it("writes a pending edit before it lets the window close", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });
    fireEvent.click(screen.getByRole("button", { name: "Add set" }));
    expect(ipcMocks.saveConfig).not.toHaveBeenCalled();

    await act(async () => ipcMocks.onSettingsClose.mock.lastCall?.[0]());
    expect(ipcMocks.saveConfig).toHaveBeenCalledTimes(1);
    expect(ipcMocks.closeSettings).toHaveBeenCalledTimes(1);
  });

  it("manages wheels, drag-swaps slots, and resets selection on delete", async () => {
    render(<Settings />);
    await screen.findByRole("heading", { name: "Whirl settings" });

    const slotsList = screen.getByRole("list", { name: "Slots" });
    const slotItems = within(slotsList).getAllByRole("listitem");
    const firstRow = slotItems[0];
    const thirdRow = slotItems[2];
    if (!firstRow || !thirdRow) throw new Error("Expected slot rows");
    fireEvent.dragStart(firstRow);
    fireEvent.dragOver(thirdRow);
    fireEvent.drop(thirdRow);
    expect(screen.getByRole("button", { name: "1. Empty" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "3. Apps" })).not.toBeNull();

    const wheelSelect = asSelect(screen.getByLabelText("Wheel"));
    fireEvent.change(wheelSelect, { target: { value: "text-set" } });
    expect(asButton(screen.getByRole("button", { name: "Remove wheel" })).disabled).toBe(true);

    fireEvent.change(wheelSelect, { target: { value: "app-code" } });
    expect(asButton(screen.getByRole("button", { name: "Remove wheel" })).disabled).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Remove wheel" }));

    expect(asSelect(screen.getByLabelText("Wheel")).value).toBe("set-1");

    fireEvent.click(screen.getByRole("button", { name: "Add set" }));
    expect(asInput(screen.getByLabelText("Wheel name")).value).toBe("New set");

    fireEvent.change(asInput(screen.getByRole("textbox", { name: "App" })), {
      target: { value: "OBS64.EXE" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Add app wheel" }));
    expect(asInput(screen.getByLabelText("Wheel name")).value).toBe("obs64.exe");

    fireEvent.change(wheelSelect, { target: { value: "set-1" } });
    const wheelName = asInput(screen.getByLabelText("Wheel name"));
    fireEvent.change(wheelName, { target: { value: "M" } });
    fireEvent.change(wheelName, { target: { value: "MyWheel" } });
    expect(asInput(screen.getByLabelText("Wheel name")).value).toBe("MyWheel");

    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(asInput(screen.getByLabelText("Wheel name")).value).toBe("Main");
  });
});
