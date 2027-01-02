//! The resting wheel as a picture, 520 pixels: what the page shows until the wasm is there. It
//! counts in the first view, so it is not the screen's own size. And the other wheels of the
//! website's floor, each drawn the same way.
//! Usage: poster <wheel font> <note font> <out.png> <floor folder>

use std::error::Error;
use std::path::Path;
use std::time::Instant;

use serde_json::json;
use whirl_web::{Kind, Wheel};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut next = || {
        args.next()
            .ok_or("usage: poster <wheel font> <note font> <out> <floor folder>")
    };
    let (mono, ui, out, floor) = (next()?, next()?, next()?, next()?);
    let (mono, ui) = (std::fs::read(mono)?, std::fs::read(ui)?);
    let now = Instant::now();
    let fresh = |kind| {
        let mut wheel = Wheel::new(kind, mono.clone(), ui.clone(), now);
        // At rest: the opening starts with the first picture, so a later time alone is not past it.
        wheel.command(&json!({"t": "animate", "on": false}), now);
        wheel
    };
    let save = |mut wheel: Wheel, path: &Path| -> Result<(), Box<dyn Error>> {
        wheel.draw(520, now);
        let pixels = wheel
            .surface()
            .and_then(|surface| surface.pixmap())
            .ok_or("nothing was drawn")?;
        pixels.save_png(path)?;
        Ok(())
    };
    save(fresh(Kind::Everyday), Path::new(&out))?;

    let floor = Path::new(&floor);
    std::fs::create_dir_all(floor)?;
    let file = |name: &str| floor.join(format!("{name}.png"));
    save(fresh(Kind::Everyday), &file("everything"))?;
    let mut more = fresh(Kind::Everyday);
    more.command(&json!({"t": "open", "index": 1}), now);
    save(more, &file("more"))?;
    for (name, app) in [("text", None), ("code", Some("code.exe"))] {
        let mut wheel = fresh(Kind::Everyday);
        wheel.show_for(app, now);
        save(wheel, &file(name))?;
    }
    for (name, files) in [
        ("jpg", &["a.jpg"][..]),
        ("pdf", &["a.pdf"]),
        ("mp4", &["a.mp4"]),
        ("png", &["a.png", "b.png"]),
        ("mix", &["a.jpg", "b.pdf"]),
    ] {
        let mut wheel = fresh(Kind::Files);
        let files: Vec<_> = files.iter().map(|name| json!({"name": name})).collect();
        wheel.command(&json!({"t": "files", "files": files}), now);
        save(wheel, &file(name))?;
    }
    Ok(())
}
