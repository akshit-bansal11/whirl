//! The library icons and the person's own ones, drawn for `paint`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use whirl_core::icon_name::{self, IconName};
use whirl_core::library_names::LIBRARY;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING,
};
use windows::core::Result;

use super::{Canvas, rgb, trace};
use crate::library_icons::DRAWINGS;
use crate::own_icons::{self, Icon};
use crate::svg::{self, Segment};

/// The own icons a surface has drawn: read when first drawn, freed with the surface, so with
/// the wheel. A missing one is remembered too, to be logged once.
pub type Cache = RefCell<HashMap<String, Option<Rc<Icon>>>>;

impl Canvas<'_> {
    /// Draws `name` on the 24 x 24 grid if it is a library icon or a readable own one. False
    /// leaves it to the built-in icons, whose fallback a damaged one gets too.
    pub(super) fn stored(&self, name: &str, colour: D2D1_COLOR_F, opacity: f32) -> Result<bool> {
        let kind = icon_name::parse(name);
        if let Some(IconName::Library(plain)) = kind {
            let Some(at) = LIBRARY.iter().position(|(known, _)| *known == plain) else {
                return Ok(false);
            };
            let (strokes, fills) = DRAWINGS[at];
            for fill in fills {
                self.fill(&svg::parse(fill), true, colour, opacity)?;
            }
            if !strokes.is_empty() {
                let segments = svg::parse(strokes);
                let path = self.path(|sink| trace(sink, &segments))?;
                let brush = self.colour(colour, opacity);
                // SAFETY: drawing on our own target.
                unsafe {
                    self.target
                        .DrawGeometry(&path, brush, 1.5, &self.painter.round);
                }
            }
            return Ok(true);
        }
        if !matches!(kind, Some(IconName::Own(_))) {
            return Ok(false);
        }
        let icon = self
            .own
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert_with(|| {
                let dir = self.painter.own_dir.as_deref()?;
                own_icons::load(dir, name).map(Rc::new)
            })
            .clone();
        let Some(icon) = icon else {
            return Ok(false);
        };
        for part in &icon.parts {
            let (ink, alpha) = match (self.system, icon.own) {
                (true, _) => (colour, 1.0),
                (false, true) => (rgb(part.color), part.alpha),
                (false, false) => (colour, part.alpha),
            };
            self.fill(&part.segments, part.even_odd, ink, opacity * alpha)?;
        }
        Ok(true)
    }

    fn fill(
        &self,
        segments: &[Segment],
        even_odd: bool,
        colour: D2D1_COLOR_F,
        opacity: f32,
    ) -> Result<()> {
        let path = self.path(|sink| {
            let mode = if even_odd {
                D2D1_FILL_MODE_ALTERNATE
            } else {
                D2D1_FILL_MODE_WINDING
            };
            // SAFETY: set before the first figure.
            unsafe { sink.SetFillMode(mode) };
            trace(sink, segments);
        })?;
        // SAFETY: drawing on our own target.
        unsafe {
            self.target
                .FillGeometry(&path, self.colour(colour, opacity), None);
        }
        Ok(())
    }
}
