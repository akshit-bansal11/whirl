fn main() {
    let commands = &[
        "wheel_mounted",
        "painted",
        "close_wheel",
        "set_ring",
        "begin_hold",
        "cancel_hold",
        "ring_children",
        "activate",
        "cancel_convert",
        "undo_last",
        "get_config",
        "save_config",
        "default_config",
        "list_apps",
        "get_autostart",
        "set_autostart",
        "filee_status",
        "install_filee",
    ];
    let attrs = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(commands));
    if let Err(e) = tauri_build::try_build(attrs) {
        panic!("tauri build failed: {e:#}");
    }
}
