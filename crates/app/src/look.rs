//! How the wheel looks, in the numbers and rules every painter follows: colours, where sectors,
//! icons and labels go, and how they turn in a movement. All lengths are wheel units, a
//! 520 x 520 square. Nothing is drawn here.

use std::sync::atomic::{AtomicU8, Ordering};

use whirl_core::config::IconWeight;
use whirl_core::geometry::{
    self, C, Fitted, HUB, HUE, OPTION_OUTER, OUTER, R, Sizes, encode, from_oklab,
    option_label_sized, ring_label_sized, shade, slot_label_sized, text_width, to_oklab,
};
use whirl_core::view::ViewItem;
use whirl_core::wheel_state::{State, fan_of, shown};

use crate::motion::{Lit, Pose};

/// A picture is drawn this much larger than a built-in icon, whose strokes leave a margin.
pub const PICTURE_GROW: f32 = 1.15;
/// The side of a stored picture.
pub const PICTURE_SIDE: u32 = 96;
pub const NOTE_SIDE: f32 = 224.0;
pub const NOTE_FONT: f32 = 15.0;
pub const NOTE_LINE: f32 = NOTE_FONT * 1.45;
/// The baseline of a line of the note, below its top.
pub const NOTE_BASELINE: f32 = NOTE_LINE * 0.76;

/// A colour in sRGB, not premultiplied. All numbers are 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// The weight of the lines of the library icons, from the config.
// ponytail: one value for the whole program, as there is one config.
static WEIGHT: AtomicU8 = AtomicU8::new(IconWeight::Normal as u8);

pub fn set_weight(weight: IconWeight) {
    WEIGHT.store(weight as u8, Ordering::Relaxed);
}

pub fn weight() -> IconWeight {
    match WEIGHT.load(Ordering::Relaxed) {
        0 => IconWeight::Thin,
        2 => IconWeight::Bold,
        _ => IconWeight::Normal,
    }
}

/// The width of the line on the 24 x 24 grid, for an icon `pixels` wide: the weight's own, and a
/// little more under 24 pixels, a quarter of a unit at 12, so that small marks do not fade.
pub fn line_width(weight: IconWeight, pixels: f32) -> f32 {
    let own = match weight {
        IconWeight::Thin => 1.0,
        IconWeight::Normal => 1.5,
        IconWeight::Bold => 2.5,
    };
    own + ((24.0 - pixels) / 48.0).clamp(0.0, 0.25)
}

/// The colour `0xrrggbb`, not see-through.
pub fn rgb(value: u32) -> Rgba {
    let channel = |shift: u32| ((value >> shift) & 0xff) as f32 / 255.0;
    Rgba {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

/// The colours of one wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub disc: Rgba,
    pub hub: Rgba,
    pub text: Rgba,
    pub sub: Rgba,
    pub groove: Rgba,
    pub rim: Rgba,
    /// What cannot be used. Still 3:1 against the disc.
    pub dim: Rgba,
    /// A contrast theme: (highlight, highlight text).
    pub contrast: Option<(Rgba, Rgba)>,
}

impl Colours {
    /// The slate colours of `tokens.css`.
    pub fn slate() -> Self {
        Self {
            disc: rgb(0x1d1d1f),
            hub: rgb(0x060607),
            text: rgb(0xf4f4f5),
            sub: rgb(0xa5a5ab),
            groove: white(15.0 / 255.0),
            rim: white(36.0 / 255.0),
            dim: rgb(0x7a7a80),
            contrast: None,
        }
    }

    /// The colours of a contrast theme, from the five a system names.
    pub fn contrasting(
        canvas: Rgba,
        text: Rgba,
        dim: Rgba,
        highlight: Rgba,
        highlight_text: Rgba,
    ) -> Self {
        Self {
            disc: canvas,
            hub: canvas,
            text,
            sub: text,
            groove: Rgba::default(),
            rim: text,
            dim,
            contrast: Some((highlight, highlight_text)),
        }
    }
}

pub fn mix(from: Rgba, to: Rgba, by: f32) -> Rgba {
    let channel = |a: f32, b: f32| a + (b - a) * by;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

/// `color-mix(in oklab, hue 42%, disc)`, the fill of a selected sector.
pub fn selected_fill(hue: Rgba, disc: Rgba) -> Rgba {
    // As 0xRRGGBB, the form the shared colour maths takes.
    let oklab = |c: Rgba| {
        let byte = |v: f32| (v * 255.0).round() as u32;
        to_oklab(geometry::linear(
            (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b),
        ))
    };
    let (h, d) = (oklab(hue), oklab(disc));
    let [r, g, b] = from_oklab([0, 1, 2].map(|i| h[i] * 0.42 + d[i] * 0.58));
    Rgba {
        r: encode(r) as f32,
        g: encode(g) as f32,
        b: encode(b) as f32,
        a: 1.0,
    }
}

/// An affine transform `[m11, m12, m21, m22, dx, dy]`, applied to row vectors.
pub type Matrix = [f32; 6];

pub const STILL: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `first`, then `then`.
pub fn chain(first: Matrix, then: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = first;
    let [g, h, i, j, k, l] = then;
    [
        a * g + b * i,
        a * h + b * j,
        c * g + d * i,
        c * h + d * j,
        e * g + f * i + k,
        e * h + f * j + l,
    ]
}

/// Scales by `k` and turns by `degrees`, both about the centre of the wheel.
pub fn about_centre(k: f32, degrees: f32) -> Matrix {
    let c = C as f32;
    about((c, c), k, degrees)
}

/// Scales by `k` and turns by `degrees`, both about `(x, y)`.
pub fn about((x, y): (f32, f32), k: f32, degrees: f32) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    chain(
        chain(
            [1.0, 0.0, 0.0, 1.0, -x, -y],
            [k * cos, k * sin, -k * sin, k * cos, 0.0, 0.0],
        ),
        [1.0, 0.0, 0.0, 1.0, x, y],
    )
}

/// `text` on one line and in its own order: line breaks, other control characters and
/// direction overrides, with which a window title could pose as another, become spaces.
pub fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

/// The low line of the hub as two: "… for more" is wider than the hub at that height.
pub fn hub_low(low: &str) -> (&str, &str) {
    match low.strip_suffix(" for more") {
        Some(low) => (low, "for more"),
        None => (low, ""),
    }
}

/// One drawn sector.
pub struct Drawn<'a> {
    pub item: Option<&'a ViewItem>,
    /// Its colour, `0xRRGGBB`.
    pub hue: u32,
    pub selected: bool,
    pub r: (f64, f64),
    pub a: (f64, f64),
    pub gap: f64,
    /// The child whose options follow it.
    pub anchor: bool,
}

/// Where a sector's icon and label go.
pub struct Place {
    /// The middle of the icon.
    pub x: f32,
    pub icon_y: f32,
    /// The middle of the label and its baseline.
    pub text_x: f32,
    pub text_y: f32,
    pub font: f32,
    pub icon: f32,
    pub label: String,
    /// The second line of a label broken in two, else empty, and how far below the first.
    pub more: String,
    pub line: f32,
}

fn stacked(at: Fitted) -> Place {
    Place {
        x: at.x as f32,
        icon_y: at.icon_y as f32,
        text_x: at.x as f32,
        text_y: at.text_y as f32,
        font: at.font as f32,
        icon: at.icon as f32,
        label: at.text,
        more: at.more,
        line: at.line as f32,
    }
}

pub fn place_of(drawn: &Drawn<'_>, item: &ViewItem) -> Place {
    place_with(drawn, item, &mut text_width)
}

/// [`place_of`] for a painter that knows how wide its font draws a text at a size.
pub fn place_with(
    drawn: &Drawn<'_>,
    item: &ViewItem,
    width: &mut dyn FnMut(&str, f64) -> f64,
) -> Place {
    place_sized(drawn, item, Sizes::default(), width)
}

/// [`place_with`] in the user's sizes.
pub fn place_sized(
    drawn: &Drawn<'_>,
    item: &ViewItem,
    sizes: Sizes,
    width: &mut dyn FnMut(&str, f64) -> f64,
) -> Place {
    let (a0, a1) = drawn.a;
    stacked(if drawn.r.1 == OPTION_OUTER {
        option_label_sized(a0, a1, &item.label, sizes, width)
    } else if drawn.gap > 2.0 {
        ring_label_sized(a0, a1, &item.label, sizes, width)
    } else {
        slot_label_sized(a0, a1, &item.label, sizes, width)
    })
}

/// The colours and line widths of one sector that holds an item.
pub struct Style {
    pub fill: Rgba,
    /// The stroke just inside the outer edge, and its width.
    pub edge: Rgba,
    pub width: f32,
    /// The icon.
    pub ink: Rgba,
    /// The label: white on every level, the colour of the place is left to the icon and the edge.
    pub name: Rgba,
    /// A contrast theme outlines the whole sector as well.
    pub outline: Option<Rgba>,
}

/// The sector's colour, before anything else is taken into account.
fn hue_of(hue: u32, colours: &Colours) -> Rgba {
    match colours.contrast {
        Some(_) => colours.text,
        None => rgb(hue),
    }
}

/// How a sector with `item` looks when it is lit this far.
pub fn style(drawn: &Drawn<'_>, item: &ViewItem, colours: &Colours, lit: f32) -> Style {
    let hue = match (item.icon.as_str(), colours.contrast) {
        ("+", None) => colours.sub,
        _ => hue_of(drawn.hue, colours),
    };
    // A contrast theme changes at once; the other colours fade.
    let (fill, edge, ink) = match (drawn.selected, colours.contrast) {
        (true, Some((highlight, on))) => (highlight, highlight, on),
        (false, Some(_)) => (colours.disc, hue, hue),
        (_, None) => (
            mix(colours.disc, selected_fill(hue, colours.disc), lit),
            mix(hue, colours.text, lit),
            mix(hue, colours.text, lit),
        ),
    };
    // Highlighted or not, it has no colour: the outline alone says where the highlight is.
    let (fill, edge, ink) = match item.off.is_some() {
        true if drawn.selected => (colours.disc, colours.text, colours.dim),
        true => (colours.disc, colours.dim, colours.dim),
        false => (fill, edge, ink),
    };
    Style {
        fill,
        edge,
        width: match colours.contrast {
            Some(_) if drawn.selected => 5.0,
            Some(_) => 2.0,
            None => 2.0 + 3.0 * lit,
        },
        ink,
        // A contrast theme's colours are the system's; what cannot be used stays grey.
        name: match colours.contrast {
            None if item.off.is_none() => colours.text,
            _ => ink,
        },
        outline: colours.contrast.map(|_| colours.text),
    }
}

/// The 1-wide edge of a place that holds nothing.
pub fn empty_edge(colours: &Colours) -> Rgba {
    match colours.contrast {
        Some(_) => colours.text,
        None => colours.groove,
    }
}

/// How far a sector is lit.
pub fn lit(drawn: &Drawn<'_>, key: Lit, pose: &Pose) -> f32 {
    let moving = pose.lit.iter().flatten().find(|l| l.0 == key);
    let whole = if drawn.selected { 1.0 } else { 0.0 };
    moving.map_or(whole, |l| l.1)
}

pub fn slot_angle(slot: usize, count: usize) -> f64 {
    360.0 / count.max(1) as f64 * slot as f64
}

/// The transforms of one sector of a ring that is `out` of the way out of its slot, at the
/// angle `from`: of its shape, and of its icon and label, which stay upright.
pub fn fan_turn(drawn: &Drawn<'_>, from: f64, out: f32) -> (Matrix, Matrix) {
    let mid = (drawn.a.0 + drawn.a.1) / 2.0;
    let away = (from - mid + 180.0).rem_euclid(360.0) - 180.0;
    let turned = away as f32 * 0.65 * (1.0 - out);
    let local = about_centre(0.92 + 0.08 * out, turned);
    // All the way out nothing is turned, and the place need not be looked for.
    let moving = drawn.item.filter(|_| out < 1.0);
    let upright = moving.map_or(local, |item| {
        let place = place_of(drawn, item);
        let (x, y) = (place.x, (place.icon_y + place.text_y) / 2.0);
        let [a, b, c, d, e, f] = local;
        [
            1.0,
            0.0,
            0.0,
            1.0,
            a * x + c * y + e - x,
            b * x + d * y + f - y,
        ]
    });
    (local, upright)
}

/// The sectors of the slots, and of the open ring.
pub fn sectors(state: &State) -> (Vec<Drawn<'_>>, Vec<Drawn<'_>>) {
    let items: Vec<_> = shown(state)
        .iter()
        .map(|s| s.as_ref().map(|s| s.item))
        .collect();
    let on = state.on.filter(|_| state.kid.is_none());
    let slots = slot_sectors(&items, state.ring, on);
    let kids = state.ring.map_or_else(Vec::new, |ring| {
        ring_sectors(&items, ring, state.sub, state.kid)
    });
    (slots, kids)
}

fn shave(n: usize) -> f64 {
    if n > 1 { 0.0 } else { 0.05 }
}

pub fn slot_sectors<'a>(
    items: &[Option<&'a ViewItem>],
    ring: Option<usize>,
    on: Option<usize>,
) -> Vec<Drawn<'a>> {
    let count = items.len();
    let width = 360.0 / count as f64;
    items
        .iter()
        .enumerate()
        .map(|(i, &item)| Drawn {
            item,
            hue: HUE[i % HUE.len()],
            selected: Some(i) == ring || Some(i) == on,
            r: (HUB + 4.0, R),
            a: (
                (i as f64 - 0.5) * width,
                (i as f64 + 0.5) * width - shave(count),
            ),
            gap: if count > 1 { 1.5 } else { 0.0 },
            anchor: false,
        })
        .collect()
}

pub fn ring_sectors<'a>(
    items: &[Option<&'a ViewItem>],
    ring: usize,
    sub: Option<usize>,
    kid: Option<usize>,
) -> Vec<Drawn<'a>> {
    let Some((held, fan)) = fan_of(items, ring, sub) else {
        return Vec::new();
    };
    let n = held.len();
    // The child whose options are showing keeps the plain colour: the shades are for them.
    let first = usize::from(sub.is_some());
    held.into_iter()
        .enumerate()
        .map(|(i, item)| Drawn {
            item: Some(item),
            hue: match i.checked_sub(first) {
                Some(at) => shade(ring, at, n - first),
                None => HUE[ring % HUE.len()],
            },
            selected: Some(i) == kid || (sub.is_some() && i == 0),
            // The options are lower than the child they came from.
            r: (
                geometry::G,
                if sub.is_some() && i > 0 {
                    OPTION_OUTER
                } else {
                    OUTER
                },
            ),
            a: (
                fan.start + (i as f64 - 0.5) * fan.width,
                fan.start + (i as f64 + 0.5) * fan.width - shave(n),
            ),
            gap: 5.0,
            anchor: sub.is_some() && i == 0,
        })
        .collect()
}

/// Where each sector on screen puts its label.
pub fn places(state: &State) -> (Vec<Option<Place>>, Vec<Place>) {
    let (slots, kids) = sectors(state);
    let of = |d: &Drawn<'_>| d.item.map(|item| place_of(d, item));
    (
        slots.iter().map(of).collect(),
        kids.iter().filter_map(of).collect(),
    )
}

/// The click area: a little wider than what is seen, and wider still with a ring open.
pub fn reach(ring: bool) -> f64 {
    if ring { OUTER + 2.0 } else { R + 4.0 }
}

/// The radius of the hold and progress ring.
pub const ARC: f64 = HUB - 6.0;

#[cfg(test)]
mod line_tests {
    use super::*;

    #[test]
    fn small_icons_have_a_slightly_heavier_line() {
        assert_eq!(line_width(IconWeight::Normal, 24.0), 1.5);
        assert_eq!(line_width(IconWeight::Thin, 48.0), 1.0);
        assert_eq!(line_width(IconWeight::Normal, 12.0), 1.75);
        assert_eq!(line_width(IconWeight::Bold, 8.0), 2.75);
    }
}
