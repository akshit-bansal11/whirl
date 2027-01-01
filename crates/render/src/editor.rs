//! The picture of the wheel that is edited, as the settings window of a system without Direct2D
//! shows it: the items slide to their places, and a drag shows where it will land.

use std::time::Instant;

use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Stroke, Transform};
use whirl_app::look::Rgba;
use whirl_app::motion::ease_out;
use whirl_app::settings_ui::drag::Drag;
use whirl_app::settings_ui::form::{Model, Page};
use whirl_app::settings_ui::slide::{self, Shift};
use whirl_app::settings_ui::wheel::{self, Target};
use whirl_core::geometry::SIZE;
use whirl_core::wheel_state::State;

use crate::{Colours, Frame, Renderer, Surface};

/// How long the items take to slide to their places.
const SLIDE_MS: f32 = 150.0;
/// The width of the line where a drop lands, in logical pixels.
const MARK: f32 = 5.0;

/// What the editor keeps of the wheel between two pictures.
#[derive(Default)]
pub struct EditorWheel {
    drawn: Option<(State, Surface)>,
    slide: Shift,
    since: Option<Instant>,
    opening: bool,
    mark: Option<[(f64, f64); 2]>,
}

impl EditorWheel {
    /// Takes in what the window shows now, `side` pixels square. `animate` is off where the
    /// system asks for less motion. `false`: there is no wheel to show.
    pub fn update(
        &mut self,
        model: Option<&Model>,
        drag: Option<&Drag>,
        side: u32,
        animate: bool,
    ) -> bool {
        let model = model.filter(|m| m.page == Page::Wheels && m.new_wheel.is_none());
        let (Some(model), true) = (model, side > 0) else {
            *self = Self::default();
            return false;
        };
        let drag = drag.filter(|d| d.moving);
        let over = drag.and_then(|d| d.over);
        self.mark = over.and_then(|over| wheel::mark(model, over));
        let picture = wheel::picture_of(
            model,
            match over {
                Some(Target::Spot(spot)) => Some(spot),
                _ => None,
            },
        );
        if self
            .drawn
            .as_ref()
            .is_some_and(|(drawn, s)| *drawn == picture && s.size() == side)
        {
            return true;
        }
        // Items that move slide from where they are now, so a new move can interrupt one.
        let moved = self.drawn.as_ref().and_then(|(drawn, s)| {
            (s.size() == side && (drawn.model != picture.model || drawn.ring != picture.ring)).then(
                || {
                    let now = slide::scaled(&self.slide, 1.0 - self.progress());
                    let shift = slide::between(drawn, &now, &picture);
                    (shift, picture.ring.is_some() && drawn.ring != picture.ring)
                },
            )
        });
        let kept = self.drawn.take().map(|(_, surface)| surface);
        let Some(surface) = kept
            .filter(|s| s.size() == side)
            .or_else(|| Surface::new(side))
        else {
            return false;
        };
        self.drawn = Some((picture, surface));
        match moved {
            Some((shift, opening)) if drag.is_none() && animate => {
                (self.slide, self.opening) = (shift, opening);
                self.since = Some(Instant::now());
            }
            // A selection is shown at once.
            Some(_) => self.since = None,
            None => {}
        }
        true
    }

    /// Whether items are still on their way: the window draws again soon.
    pub fn moving(&self) -> bool {
        self.since.is_some()
    }

    /// How far the slide is, eased. 1 when nothing moves.
    fn progress(&self) -> f32 {
        self.since.map_or(1.0, |at| {
            let done = at.elapsed().as_secs_f32() * 1000.0 / SLIDE_MS;
            if done >= 1.0 { 1.0 } else { ease_out(done) }
        })
    }

    /// The wheel at this moment. `ink` is the colour of the landing mark, `scale` the window's
    /// pixels to a logical one.
    pub fn picture(
        &mut self,
        renderer: &mut Renderer,
        colours: &Colours,
        ink: Rgba,
        scale: f32,
    ) -> Option<Pixmap> {
        let done = self.progress();
        let (state, surface) = self.drawn.as_mut()?;
        let mut frame = Frame::default();
        if self.opening {
            frame.pose.ring = done;
        }
        let shift = slide::scaled(&self.slide, 1.0 - done);
        renderer.draw_shifted(surface, state, frame, colours, shift);
        if done >= 1.0 {
            self.since = None;
        }
        let mut out = surface.pixmap()?.clone();
        if let Some([from, to]) = self.mark {
            let unit = f64::from(out.width()) / SIZE;
            let mut line = PathBuilder::new();
            line.move_to((from.0 * unit) as f32, (from.1 * unit) as f32);
            line.line_to((to.0 * unit) as f32, (to.1 * unit) as f32);
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba(ink.r, ink.g, ink.b, ink.a)?);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: MARK * scale,
                ..Stroke::default()
            };
            if let Some(line) = line.finish() {
                out.stroke_path(&line, &paint, &stroke, Transform::identity(), None);
            }
        }
        Some(out)
    }
}
