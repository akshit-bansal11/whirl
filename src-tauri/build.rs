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
    tauri_build::build();
}
