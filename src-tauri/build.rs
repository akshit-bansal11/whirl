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
    ];
    let attrs = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(commands));
    if let Err(e) = tauri_build::try_build(attrs) {
        panic!("tauri build failed: {e:#}");
    }
}
