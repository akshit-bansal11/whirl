//! What a whole frame of the usual wheel costs. Only what every version of the painter has, so
//! that two of them can be timed in one job.

use std::time::Instant;

use whirl_core::defaults::defaults;
use whirl_core::view::{Context, Mode, config_session};
use whirl_render::{Colours, Renderer};

#[test]
fn a_frame_of_the_usual_wheel() {
    let mut renderer = Renderer::new();
    let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
    let mut frame = || {
        let start = Instant::now();
        let surface = renderer.preview(model.clone(), 0, None, 520, &Colours::slate());
        assert!(surface.is_some());
        start.elapsed().as_secs_f64() * 1000.0
    };
    let first = frame();
    let mut took: Vec<f64> = (0..41).map(|_| frame()).collect();
    took.sort_by(f64::total_cmp);
    let held = renderer.held_bytes();
    println!(
        "usual at 520: first {first:.2} ms, frame {:.2} ms, held {held} bytes",
        took[took.len() / 2]
    );
}
