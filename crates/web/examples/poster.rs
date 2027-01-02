//! The resting wheel as a picture, 520 pixels: what the page shows until the wasm is there. It
//! counts in the first view, so it is not the screen's own size.
//! Usage: poster <wheel font> <note font> <out.png>

use std::error::Error;
use std::time::Instant;

use whirl_web::{Kind, Wheel};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut next = || {
        args.next()
            .ok_or("usage: poster <wheel font> <note font> <out>")
    };
    let (mono, ui, out) = (next()?, next()?, next()?);
    let now = Instant::now();
    let mut wheel = Wheel::new(
        Kind::Everyday,
        std::fs::read(mono)?,
        std::fs::read(ui)?,
        now,
    );
    // At rest: the opening starts with the first picture, so a later time alone is not past it.
    wheel.command(&serde_json::json!({"t": "animate", "on": false}), now);
    wheel.draw(520, now);
    let pixels = wheel
        .surface()
        .and_then(|surface| surface.pixmap())
        .ok_or("nothing was drawn")?;
    pixels.save_png(out)?;
    Ok(())
}
