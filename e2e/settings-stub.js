// Test only: answers the settings commands so CI can screenshot the page. Never bundled.
(() => {
  const slug = (label) => label.toLowerCase().replaceAll(" ", "-");
  const item = (label, icon, action) => ({ id: slug(label), label, icon, action });
  const leaf = (label, icon, action) => ({ id: slug(label), label, icon, body: { action } });
  const ring = (label, icon, children) => ({
    id: slug(label),
    label,
    icon,
    body: { ring: children },
  });
  const open = (target) => ({ kind: "open", target });
  const config = {
    version: 1,
    hotkey: "Alt+KeyQ",
    sets: [
      {
        id: "everyday",
        name: "Everything",
        slots: [
          ring("Apps", "LayoutGrid", [
            item("Notepad", "StickyNote", open("notepad.exe")),
            item("Calc", "Calculator", open("calc.exe")),
            item("Terminal", "Terminal", open("powershell.exe")),
          ]),
          ring("Folders", "Folder", [item("Downloads", "Download", open("shell:Downloads"))]),
          ring("Run", "Terminal", [
            item("Flush DNS", "RefreshCw", { kind: "run", command: "ipconfig /flushdns" }),
          ]),
          ring("Convert", "Repeat", [
            item("Last file", "FileDown", { kind: "convert", source: "lastDownload" }),
          ]),
          leaf("Snip", "Scan", { kind: "snip" }),
          { id: "windows", label: "Windows", icon: "AppWindow", body: "openWindows" },
          ring("Clips", "Clipboard", [
            item("History", "History", { kind: "keys", keys: "Win+V" }),
          ]),
          ring("System", "Settings", [
            item("Lock", "Lock", { kind: "system", command: "lock" }),
          ]),
        ],
      },
    ],
    text: { id: "text", name: "Selected text", slots: Array(8).fill(null) },
    apps: [],
  };
  const answers = {
    get_config: { config, problem: null },
    default_config: config,
    list_apps: [{ name: "Notepad", target: "notepad.exe" }],
    get_autostart: true,
    filee_status: { path: null, version: null },
  };
  window.__TAURI_INTERNALS__ = { invoke: async (command) => answers[command] ?? null };
  if (location.hash === "#general") {
    const timer = setInterval(() => {
      const tab = document.querySelectorAll('[role="tab"]')[1];
      if (!tab) return;
      clearInterval(timer);
      tab.click();
    }, 50);
  }
})();
