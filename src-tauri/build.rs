use std::{env, fs};

const NOTICES: &str = "../THIRD-PARTY-NOTICES.txt";
const STAND_IN: &str = "Not generated: this is a development build.\n";

/// The bundle lists the notices file, so it must exist. Only a dev build may stand in for it.
fn require_notices() {
    println!("cargo:rerun-if-changed={NOTICES}");
    if fs::read_to_string(NOTICES).is_ok_and(|text| text != STAND_IN) {
        return;
    }
    assert!(
        env::var("PROFILE").as_deref() != Ok("release"),
        "THIRD-PARTY-NOTICES.txt is missing: generate it with scripts/js-notices.mjs"
    );
    if let Err(e) = fs::write(NOTICES, STAND_IN) {
        panic!("cannot write {NOTICES}: {e}");
    }
}

fn main() {
    require_notices();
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
        "close_settings",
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
