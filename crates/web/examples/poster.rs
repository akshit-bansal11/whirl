//! The resting wheel as a picture, 1040 pixels: what the page shows until the wasm is there.
//! Usage: poster <regular font> <semibold font> <out.png>

use std::error::Error;
use std::time::{Duration, Instant};

use whirl_web::{Kind, Wheel};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut next = || args.next().ok_or("usage: poster <regular> <semibold> <out>");
    let (regular, semibold, out) = (next()?, next()?, next()?);
    let now = Instant::now();
    let mut wheel = Wheel::new(
        Kind::Everyday,
        std::fs::read(regular)?,
        std::fs::read(semibold)?,
        now,
    );
    // Past the opening.
    wheel.draw(1040, now + Duration::from_secs(1));
    let pixels = wheel
        .surface()
        .and_then(|surface| surface.pixmap())
        .ok_or("nothing was drawn")?;
    pixels.save_png(out)?;
    Ok(())
}
