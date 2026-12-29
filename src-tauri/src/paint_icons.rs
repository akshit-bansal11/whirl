//! The library icons and the person's own ones, drawn for `paint`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use whirl_core::icon_name::{self, IconName};
use whirl_core::library_names::LIBRARY;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING,
};
use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry;
use windows::core::Result;

use super::{Canvas, rgb, trace};
use crate::library_icons::DRAWINGS;
use crate::own_icons;
use crate::svg::{self, Segment};

/// One library or own icon, its geometry built.
pub struct Drawn {
    /// It keeps its own colours.
    own: bool,
    /// Lines 1.5 wide, of a library icon.
    stroke: Option<ID2D1PathGeometry>,
    fills: Vec<(ID2D1PathGeometry, u32, f32)>,
}

/// The library and own icons a surface has drawn: built when first drawn, freed with the surface,
/// so with the wheel. A missing one is remembered too, to be logged once.
pub type Cache = RefCell<HashMap<String, Option<Rc<Drawn>>>>;

impl Canvas<'_> {
    /// Draws `name` on the 24 x 24 grid if it is a library icon or a readable own one. False
    /// leaves it to the built-in icons, whose fallback a damaged one gets too.
    pub(super) fn stored(&self, name: &str, colour: D2D1_COLOR_F, opacity: f32) -> Result<bool> {
        let kind = icon_name::parse(name);
        if !matches!(kind, Some(IconName::Library(_) | IconName::Own(_))) {
            return Ok(false);
        }
        let cached = self.own.borrow().get(name).cloned();
        let drawn = match cached {
            Some(drawn) => drawn,
            None => {
                let drawn = self.build(name)?.map(Rc::new);
                self.own.borrow_mut().insert(name.to_owned(), drawn.clone());
                drawn
            }
        };
        let Some(drawn) = drawn else {
            return Ok(false);
        };
        for (path, color, alpha) in &drawn.fills {
            let (ink, alpha) = match (self.system, drawn.own) {
                (true, _) => (colour, 1.0),
                (false, true) => (rgb(*color), *alpha),
                (false, false) => (colour, *alpha),
            };
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .FillGeometry(path, self.colour(ink, opacity * alpha), None);
            }
        }
        if let Some(path) = &drawn.stroke {
            let brush = self.colour(colour, opacity);
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .DrawGeometry(path, brush, 1.5, &self.painter.round);
            }
        }
        Ok(true)
    }

    fn build(&self, name: &str) -> Result<Option<Drawn>> {
        if let Some(IconName::Library(plain)) = icon_name::parse(name) {
            let Some(at) = LIBRARY.iter().position(|(known, _)| *known == plain) else {
                return Ok(None);
            };
            let (strokes, fills) = DRAWINGS[at];
            let stroke = if strokes.is_empty() {
                None
            } else {
                let segments = svg::parse(strokes);
                Some(self.path(|sink| trace(sink, &segments))?)
            };
            return Ok(Some(Drawn {
                own: false,
                stroke,
                fills: fills
                    .iter()
                    .map(|d| Ok((self.filled(&svg::parse(d), true)?, 0, 1.0)))
                    .collect::<Result<_>>()?,
            }));
        }
        let dir = self.painter.own_dir.as_deref();
        let Some(icon) = dir.and_then(|dir| own_icons::load(dir, name)) else {
            return Ok(None);
        };
        Ok(Some(Drawn {
            own: icon.own,
            stroke: None,
            fills: icon
                .parts
                .iter()
                .map(|part| {
                    let path = self.filled(&part.segments, part.even_odd)?;
                    Ok((path, part.color, part.alpha))
                })
                .collect::<Result<_>>()?,
        }))
    }

    fn filled(&self, segments: &[Segment], even_odd: bool) -> Result<ID2D1PathGeometry> {
        self.path(|sink| {
            let mode = if even_odd {
                D2D1_FILL_MODE_ALTERNATE
            } else {
                D2D1_FILL_MODE_WINDING
            };
            // SAFETY: set before the first figure.
            unsafe { sink.SetFillMode(mode) };
            trace(sink, segments);
        })
    }
}
