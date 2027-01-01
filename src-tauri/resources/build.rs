/// Puts the icon, the version information and the manifest into the program. A build script
/// includes this file and passes the path of `app.rc`.
fn embed_resources(rc: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let part = |name: &str| std::env::var(name).unwrap_or_else(|e| panic!("{name}: {e}"));
    let (major, minor, patch) = (
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH"),
    );
    let folder = std::path::Path::new(rc).with_file_name("");
    println!("cargo:rerun-if-changed={}", folder.display());
    println!(
        "cargo:rerun-if-changed={}",
        folder.join("../icons/icon.ico").display()
    );
    let macros = [
        format!("VER_NUMBERS={major},{minor},{patch},0"),
        format!("VER_TEXT=\"{major}.{minor}.{patch}\""),
    ];
    if let Err(e) = embed_resource::compile(rc, &macros).manifest_required() {
        panic!("resources: {e}");
    }
}
