//! The wheel's shape, in wheel units: a 520 x 520 square. Angles are degrees, 0 = up, clockwise.
//! It matches `src/wheel/geometry.ts` number for number, so it computes in `f64`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use crate::wheel_state::{clip, label_width};

pub const SIZE: f64 = 520.0;
pub const C: f64 = 260.0;
pub const OUTER: f64 = 257.0;
pub const R: f64 = 172.19;
pub const HUB: f64 = 64.25;
pub const G: f64 = 177.84;

/// One colour per slot position, as `0xRRGGBB`.
pub const HUE: [u32; 8] = [
    0xf2b632, 0x35c3cf, 0xa98af5, 0x7ac83c, 0x2fbf9a, 0xf0883c, 0xf4655d, 0x8b8df6,
];

pub const LABEL_MAX: usize = 10;
pub const ICON: f64 = 20.0;
/// The wheel font is monospaced: every character is this much of the font size wide.
pub const CHAR: f64 = 0.6;
const MARGIN: f64 = 3.0;
// Half the drawn gap between two children, plus the margin.
const SIDE: f64 = 2.5 + MARGIN;
const ICON_GAP: f64 = 4.0;
const FONTS: [f64; 3] = [13.0, 12.0, 11.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Hub,
    Slot(usize),
    Child(usize),
    Outside,
    None,
}

/// The open ring: the slot it belongs to and how many children it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    pub slot: usize,
    pub count: usize,
}

/// The point at radius `r` and angle `deg`, rounded to a tenth.
pub fn pt(r: f64, deg: f64) -> (f64, f64) {
    let t = ((deg - 90.0) * std::f64::consts::PI) / 180.0;
    // Halves round up, as in JavaScript.
    let round = |v: f64| (v * 10.0 + 0.5).floor() / 10.0;
    (round(C + r * t.cos()), round(C + r * t.sin()))
}

/// An arc of radius `r` around the centre, drawn from angle `from` to angle `to`. It runs
/// clockwise when `to` is the larger angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub r: f64,
    pub from: f64,
    pub to: f64,
    pub start: (f64, f64),
    pub end: (f64, f64),
    /// The longer way round: the sector spans more than half a turn.
    pub large: bool,
}

/// A sector is `outer`, a straight line, `inner`, and a straight line back. `rim` is a stroke just
/// inside the outer edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    pub outer: Arc,
    pub inner: Arc,
    pub rim: Arc,
}

pub fn sector(r0: f64, r1: f64, a0: f64, a1: f64, gap: f64) -> Sector {
    // Half the gap as an angle at radius r, so the gap keeps one width along the edge.
    let pad = |r: f64| ((gap / r) * 57.3) / 2.0;
    let large = a1 - a0 > 180.0;
    let arc = |r: f64, from: f64, to: f64| Arc {
        r,
        from,
        to,
        start: pt(r, from),
        end: pt(r, to),
        large,
    };
    Sector {
        outer: arc(r1, a0 + pad(r1), a1 - pad(r1)),
        inner: arc(r0, a1 - pad(r0), a0 + pad(r0)),
        rim: arc(r1 - 1.0, a0 + pad(r1), a1 - pad(r1)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildArc {
    /// The angle each child takes.
    pub width: f64,
    /// The centre angle of the first child.
    pub start: f64,
}

pub fn child_arc(slot: usize, slot_count: usize, n: usize) -> ChildArc {
    let width = (360.0 / n as f64).min(36.0);
    let start = (slot as f64 * 360.0) / slot_count as f64 - ((n as f64 - 1.0) / 2.0) * width;
    ChildArc { width, start }
}

pub fn hit(x: f32, y: f32, slot_count: usize, ring: Option<Ring>) -> Hit {
    let fan = ring.map(|r| (child_arc(r.slot, slot_count, r.count), r.count));
    hit_fan(x, y, slot_count, fan)
}

/// [`hit`] for a ring that lies anywhere: its arc and how many it holds.
pub fn hit_fan(x: f32, y: f32, slot_count: usize, fan: Option<(ChildArc, usize)>) -> Hit {
    let dx = f64::from(x) - C;
    let dy = f64::from(y) - C;
    let r = dx.hypot(dy);
    let a = ((dy.atan2(dx) * 180.0) / std::f64::consts::PI + 450.0) % 360.0;
    if r < HUB {
        return Hit::Hub;
    }
    if r <= R && slot_count > 0 {
        let step = 360.0 / slot_count as f64;
        return Hit::Slot((((a + step / 2.0) % 360.0) / step).floor() as usize);
    }
    if let Some((ChildArc { width, start }, count)) = fan
        && (R..=OUTER + 30.0).contains(&r)
    {
        let index = ((((a - start + width / 2.0) % 360.0) + 360.0) % 360.0 / width).floor();
        // False for the NaN of an empty wheel.
        if index < count as f64 {
            return Hit::Child(index as usize);
        }
    }
    if r > G { Hit::Outside } else { Hit::None }
}

/// Where an outer slot puts its icon and its label. `x` is the middle of both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Label {
    pub x: f64,
    pub icon_y: f64,
    pub text_top: f64,
    pub text_y: f64,
    pub font: f64,
}

#[derive(Clone, Copy)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

// Places to try, nearest to the middle of the slot first. The sort is stable.
static OFFSETS: LazyLock<Vec<(i32, i32)>> = LazyLock::new(|| {
    let mut offsets: Vec<(i32, i32)> = (0..41 * 41).map(|i| (i % 41 - 20, i / 41 - 20)).collect();
    offsets.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
    offsets
});

/// Where a box may be: between two circles and, `side` away, between two straight edges.
#[derive(Clone, Copy)]
struct Room {
    near: f64,
    far: f64,
    side: f64,
    /// Sine and cosine of the two edges. `None`: the sector is the whole ring.
    edges: Option<[(f64, f64); 2]>,
}

impl Room {
    fn new(near: f64, far: f64, side: f64, a0: f64, a1: f64) -> Room {
        let edge = |deg: f64| ((deg * std::f64::consts::PI) / 180.0).sin_cos();
        Room {
            near,
            far,
            side,
            edges: (a1 - a0 <= 181.0).then(|| [edge(a0), edge(a1)]),
        }
    }

    fn holds(&self, rect: Rect) -> bool {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = rect;
        // The point of the box nearest the centre clears the inner edge.
        let near = (C.max(left).min(right) - C).hypot(C.max(top).min(bottom) - C);
        if near < self.near {
            return false;
        }
        [(left, top), (right, top), (left, bottom), (right, bottom)]
            .iter()
            .all(|&(x, y)| {
                let dx = x - C;
                let dy = y - C;
                // Distance clockwise past an edge.
                let past = |(sin, cos): (f64, f64)| dx * cos + dy * sin;
                dx.hypot(dy) <= self.far
                    && self
                        .edges
                        .is_none_or(|[a, b]| past(a) >= self.side && past(b) <= -self.side)
            })
    }
}

fn inside(rect: Rect, a0: f64, a1: f64) -> bool {
    Room::new(G + MARGIN, OUTER - MARGIN, SIDE, a0, a1).holds(rect)
}

fn place(x: f64, y: f64, font: f64) -> Label {
    let top = y - (ICON + ICON_GAP + font) / 2.0;
    let text_top = top + ICON + ICON_GAP;
    Label {
        x,
        icon_y: top + ICON / 2.0,
        text_top,
        text_y: text_top + font * 0.8,
        font,
    }
}

fn search_label(a0: f64, a1: f64, chars: usize) -> Label {
    let (px, py) = pt((G + OUTER) / 2.0, (a0 + a1) / 2.0);
    for font in FONTS {
        let half = (chars as f64 * CHAR * font) / 2.0;
        for &(dx, dy) in OFFSETS.iter() {
            let at = place(px + f64::from(dx), py + f64::from(dy), font);
            let text = Rect {
                left: at.x - half,
                top: at.text_top,
                right: at.x + half,
                bottom: at.text_top + font,
            };
            let icon = Rect {
                left: at.x - ICON / 2.0,
                top: at.icon_y - ICON / 2.0,
                right: at.x + ICON / 2.0,
                bottom: at.icon_y + ICON / 2.0,
            };
            if inside(text, a0, a1) && inside(icon, a0, a1) {
                return at;
            }
        }
    }
    place(px, py, 11.0)
}

type LabelKey = (u64, u64, usize);

/// Where an outer slot between `a0` and `a1` puts its icon and its label of `chars` characters, so
/// that both fit inside it. The font shrinks only when no place takes the larger one.
///
/// The search runs once for each slot and length: a redrawn frame only looks the answer up.
pub fn outer_label(a0: f64, a1: f64, chars: usize) -> Label {
    static CACHE: LazyLock<Mutex<HashMap<LabelKey, Label>>> = LazyLock::new(Mutex::default);
    *CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry((a0.to_bits(), a1.to_bits(), chars))
        .or_insert_with(|| search_label(a0, a1, chars))
}

/// The icon of an inner slot.
pub const SLOT_ICON: f64 = 24.0;
// From one line of a two-line label to the next, beyond the font.
const LEADING: f64 = 2.0;

/// An icon over a label of one or two lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    /// The middle of the icon and of every line.
    pub x: f64,
    pub icon_y: f64,
    /// The baseline of the first line.
    pub text_y: f64,
    /// From the baseline of the first line to that of the second.
    pub line: f64,
    pub font: f64,
    pub text: String,
    /// The second line, empty when there is none.
    pub more: String,
}

/// How wide a text is at a font size, when nothing better than the wheel font is known.
pub fn text_width(text: &str, font: f64) -> f64 {
    label_width(text) as f64 * CHAR * font
}

type Measure<'a> = &'a mut dyn FnMut(&str, f64) -> f64;

/// The boxes of the lines, or `false` when one of them or the icon leaves the room.
fn holds(room: &Room, at: &Fitted, icon: f64, width: Measure<'_>) -> bool {
    let square = Rect {
        left: at.x - icon / 2.0,
        top: at.icon_y - icon / 2.0,
        right: at.x + icon / 2.0,
        bottom: at.icon_y + icon / 2.0,
    };
    [(&at.text, at.text_y), (&at.more, at.text_y + at.line)]
        .into_iter()
        .filter(|(text, _)| !text.is_empty())
        .all(|(text, baseline)| {
            let half = width(text, at.font) / 2.0;
            room.holds(Rect {
                left: at.x - half,
                top: baseline - at.font * 0.8,
                right: at.x + half,
                bottom: baseline + at.font * 0.2,
            })
        })
        && room.holds(square)
}

/// Whether all of an inner slot's icon and label is inside the slot between `a0` and `a1`.
pub fn slot_holds(at: &Fitted, a0: f64, a1: f64, width: Measure<'_>) -> bool {
    // Half of the drawn gap of 1.5, plus the margin.
    let room = Room::new(HUB + 4.0 + MARGIN, R - MARGIN, 0.75 + MARGIN, a0, a1);
    holds(&room, at, SLOT_ICON, width)
}

/// The same for a child of the second level.
pub fn child_holds(at: &Fitted, a0: f64, a1: f64, width: Measure<'_>) -> bool {
    let room = Room::new(G + MARGIN, OUTER - MARGIN, SIDE, a0, a1);
    holds(&room, at, ICON, width)
}

/// The two parts of `label`, broken at the space that makes the longer one shortest.
fn halves(label: &str, font: f64, width: Measure<'_>) -> Option<(String, String)> {
    label
        .match_indices(' ')
        .map(|(at, _)| (label[..at].trim_end(), label[at + 1..].trim_start()))
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .map(|(a, b)| (width(a, font).max(width(b, font)), a, b))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, a, b)| (a.to_owned(), b.to_owned()))
}

/// Tries the label on one line and on two at each font, then cut ever shorter at the smallest.
/// `place` answers where a pair of lines goes, if it goes anywhere.
fn shrink(
    label: &str,
    width: Measure<'_>,
    mut place: impl FnMut(&str, &str, f64, Measure<'_>) -> Option<Fitted>,
) -> Option<Fitted> {
    for font in FONTS {
        if let Some(at) = place(label, "", font, &mut *width) {
            return Some(at);
        }
        if let Some((a, b)) = halves(label, font, &mut *width)
            && let Some(at) = place(&a, &b, font, &mut *width)
        {
            return Some(at);
        }
    }
    let font = FONTS[FONTS.len() - 1];
    let pair = halves(label, font, &mut *width);
    (1..label_width(label)).rev().find_map(|max| {
        let two = pair
            .as_ref()
            .and_then(|(a, b)| place(&clip(a, max), &clip(b, max), font, &mut *width));
        two.or_else(|| place(&clip(label, max), "", font, &mut *width))
    })
}

/// An inner slot between `a0` and `a1`: the icon and the label where they always are, and only a
/// label too wide for that is broken, made smaller or cut.
pub fn slot_label(a0: f64, a1: f64, label: &str, width: Measure<'_>) -> Fitted {
    let (r0, r1) = (HUB + 4.0, R);
    let (x, y) = pt((r0 + r1) / 2.0 + r1 * 0.03, (a0 + a1) / 2.0);
    let at = |text: &str, more: &str, font: f64| {
        let line = font + LEADING;
        let up = if more.is_empty() { 0.0 } else { line / 2.0 };
        Fitted {
            x,
            icon_y: y - 10.0 - up,
            text_y: y + 18.0 - up,
            line,
            font,
            text: text.to_owned(),
            more: more.to_owned(),
        }
    };
    let fitted = shrink(label, width, |text, more, font, width| {
        // The first font is today's, where a short label needs no other look.
        let place = at(text, more, font);
        slot_holds(&place, a0, a1, width).then_some(place)
    });
    fitted.unwrap_or_else(|| at(&clip(label, 1), "", FONTS[0]))
}

/// A child of the second level between `a0` and `a1`. A short label stays where [`outer_label`]
/// puts it; a longer one gets two lines, a smaller font or, at last, is cut.
pub fn ring_label(a0: f64, a1: f64, label: &str, width: Measure<'_>) -> Fitted {
    let old = |text: &str| {
        let at = outer_label(a0, a1, label_width(text));
        Fitted {
            x: at.x,
            icon_y: at.icon_y,
            text_y: at.text_y,
            line: at.font + LEADING,
            font: at.font,
            text: text.to_owned(),
            more: String::new(),
        }
    };
    if label_width(label) <= LABEL_MAX {
        let at = old(label);
        if child_holds(&at, a0, a1, &mut *width) {
            return at;
        }
    }
    let (px, py) = pt((G + OUTER) / 2.0, (a0 + a1) / 2.0);
    let fitted = shrink(label, width, |text, more, font, width| {
        let line = font + LEADING;
        let below = if more.is_empty() { 0.0 } else { line };
        let top = -(ICON + ICON_GAP + font + below) / 2.0;
        let mut at = Fitted {
            x: px,
            icon_y: py + top + ICON / 2.0,
            text_y: py + top + ICON + ICON_GAP + font * 0.8,
            line,
            font,
            text: text.to_owned(),
            more: more.to_owned(),
        };
        let (icon_y, text_y) = (at.icon_y, at.text_y);
        OFFSETS.iter().find_map(|&(dx, dy)| {
            at.x = px + f64::from(dx);
            at.icon_y = icon_y + f64::from(dy);
            at.text_y = text_y + f64::from(dy);
            child_holds(&at, a0, a1, &mut *width).then(|| at.clone())
        })
    });
    fitted.unwrap_or_else(|| old(&clip(label, LABEL_MAX)))
}

/// The name in the middle of the hub: its size, one or two lines, and where they and the line
/// under them go.
#[derive(Clone, Debug, PartialEq)]
pub struct HubName {
    pub font: f64,
    pub text: String,
    /// The second line, empty when there is none.
    pub more: String,
    /// The baselines of the two lines.
    pub text_y: f64,
    pub more_y: f64,
    /// The baseline of the small line under the name.
    pub low_y: f64,
}

const HUB_FONTS: [f64; 5] = [18.0, 16.0, 14.0, 12.0, 11.0];
// Under the middle of the hub: the name, the top of two lines and the small line under them.
const HUB_NAME: f64 = 6.0;
const HUB_BLOCK: f64 = -12.4;
const HUB_LOW: f64 = 27.0;
const HUB_LOW_FONT: f64 = 13.0;

/// How wide a line with this baseline may be and stay inside the hub.
fn hub_room(baseline: f64, font: f64) -> f64 {
    let dy = baseline - C;
    let far = (dy - font * 0.8).abs().max((dy + font * 0.2).abs());
    2.0 * ((HUB - MARGIN).powi(2) - far * far).max(0.0).sqrt()
}

/// A name that fits is where it always was; a longer one is broken in two, made smaller or, at
/// last, cut.
pub fn hub_name(name: &str, width: Measure<'_>) -> HubName {
    let at = |text: &str, more: &str, font: f64| {
        let first = if more.is_empty() {
            C + HUB_NAME
        } else {
            C + HUB_BLOCK + font * 0.8
        };
        let second = first + font + LEADING;
        let bottom = if more.is_empty() { first } else { second } + font * 0.2;
        HubName {
            font,
            text: text.to_owned(),
            more: more.to_owned(),
            text_y: first,
            more_y: second,
            // Pushed down only when the name reaches it.
            low_y: (bottom + HUB_LOW_FONT * 0.8 + 0.4).max(C + HUB_LOW),
        }
    };
    let fits = |name: &HubName, width: Measure<'_>| {
        [(&name.text, name.text_y), (&name.more, name.more_y)]
            .into_iter()
            .all(|(text, y)| text.is_empty() || width(text, name.font) <= hub_room(y, name.font))
    };
    for font in HUB_FONTS {
        let one = at(name, "", font);
        if fits(&one, &mut *width) {
            return one;
        }
        if let Some((a, b)) = halves(name, font, &mut *width) {
            let two = at(&a, &b, font);
            if fits(&two, &mut *width) {
                return two;
            }
        }
    }
    let font = HUB_FONTS[HUB_FONTS.len() - 1];
    let pair = halves(name, font, &mut *width);
    let cut = (1..label_width(name)).rev().find_map(|max| {
        let two = pair
            .as_ref()
            .map(|(a, b)| at(&clip(a, max), &clip(b, max), font));
        two.filter(|two| fits(two, &mut *width))
            .or_else(|| Some(at(&clip(name, max), "", font)).filter(|one| fits(one, &mut *width)))
    });
    cut.unwrap_or_else(|| at(&clip(name, 1), "", font))
}

/// The small line under a name: whole at its usual place, cut to the hub where it was pushed down.
pub fn hub_low_text(low: &str, low_y: f64, width: Measure<'_>) -> String {
    if low_y <= C + HUB_LOW {
        return low.to_owned();
    }
    let room = hub_room(low_y, HUB_LOW_FONT);
    (1..=label_width(low))
        .rev()
        .map(|max| clip(low, max))
        .find(|text| width(text, HUB_LOW_FONT) <= room)
        .unwrap_or_default()
}

/// sRGB `0xRRGGBB` as linear light.
pub fn linear(rgb: u32) -> [f64; 3] {
    let channel = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xff) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [channel(16), channel(8), channel(0)]
}

/// Linear sRGB as Oklab.
pub fn to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

/// Oklab as linear sRGB, which may lie outside what sRGB can show.
pub fn from_oklab([light, a, b]: [f64; 3]) -> [f64; 3] {
    let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (light - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ]
}

/// Linear light as an sRGB channel from 0 to 1, cut to what sRGB can show.
pub fn encode(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// The Oklab lightness of the first and the last shade of a ring.
const SHADES: (f64, f64) = (0.92, 0.65);

/// The colour of item `index` of `count` in a ring of the slot `slot`: the slot's own hue, in even
/// steps from light to dark. A ring of one has the plain colour.
pub fn shade(slot: usize, index: usize, count: usize) -> u32 {
    let plain = HUE[slot % HUE.len()];
    if count < 2 {
        return plain;
    }
    let light = SHADES.0 - (SHADES.0 - SHADES.1) * index as f64 / (count - 1) as f64;
    let [_, a, b] = to_oklab(linear(plain));
    let at = |chroma: f64| from_oklab([light, a * chroma, b * chroma]);
    let shown = |rgb: [f64; 3]| rgb.iter().all(|c| (0.0..=1.0).contains(c));
    // The most of the chroma that sRGB can show at this lightness.
    let (mut low, mut high) = (0.0, 1.0);
    if shown(at(1.0)) {
        low = 1.0;
    } else {
        for _ in 0..16 {
            let half = (low + high) / 2.0;
            if shown(at(half)) {
                low = half;
            } else {
                high = half;
            }
        }
    }
    at(low)
        .iter()
        .fold(0, |rgb, &c| (rgb << 8) | (encode(c) * 255.0).round() as u32)
}

/// The outer edge of the third ring: a quarter of the second one's height.
pub const THIN: f64 = G + (OUTER - G) * 0.25;
pub const THIN_ICON: f64 = 12.0;
pub const THIN_FONT: f64 = 11.0;
// Where the middle of a line lies: the longest label still ends inside the ring.
const THIN_R: f64 = 186.5;
const THIN_GAPS: [f64; 2] = [4.0, 2.0];

/// Icon and label on one line in a sector of the third ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The middle of the icon.
    pub x: f64,
    pub y: f64,
    /// The middle of the label and its baseline, before the turn about the icon.
    pub text_x: f64,
    pub text_y: f64,
    /// Degrees clockwise about the icon. Never past 90 either way, so nothing reads upside down.
    pub turn: f64,
    /// How many places of the label fit.
    pub chars: usize,
}

/// The line of the sector between `a0` and `a1` for a label of `chars` places. The space between
/// icon and label shrinks before the label does.
pub fn thin_line(a0: f64, a1: f64, chars: usize) -> Line {
    let mid = (a0 + a1) / 2.0;
    let half = ((a1 - a0) / 2.0).to_radians();
    // The nearest a corner comes to the side of the sector: 2.5 of drawn gap and 1 of margin.
    let room = 2.0 * ((THIN_R - THIN_ICON / 2.0) * half.sin() - 3.5) / half.cos();
    let place = CHAR * THIN_FONT;
    let wide = |chars: usize, gap: f64| THIN_ICON + gap + chars as f64 * place;
    let gap = THIN_GAPS
        .into_iter()
        .find(|&gap| wide(chars, gap) <= room)
        .unwrap_or(THIN_GAPS[1]);
    let fit = ((room - wide(0, gap)) / place).floor().max(0.0) as usize;
    let chars = chars.min(fit);
    let all = if chars == 0 {
        THIN_ICON
    } else {
        wide(chars, gap)
    };
    let around = mid.rem_euclid(360.0);
    let turn = if around <= 90.0 {
        around
    } else if around < 270.0 {
        around - 180.0
    } else {
        around - 360.0
    };
    let (cx, cy) = pt(THIN_R, mid);
    let along = (THIN_ICON - all) / 2.0;
    let (sin, cos) = turn.to_radians().sin_cos();
    let (x, y) = (cx + along * cos, cy + along * sin);
    Line {
        x,
        y,
        text_x: x + THIN_ICON / 2.0 + gap + chars as f64 * place / 2.0,
        text_y: y + THIN_FONT * 0.35,
        turn,
        chars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wheel_state::{clip, label_width};

    #[test]
    fn measures_angles_clockwise_from_up() {
        assert_eq!(pt(100.0, 0.0), (260.0, 160.0));
        assert_eq!(pt(100.0, 90.0), (360.0, 260.0));
    }

    #[test]
    fn draws_a_closed_sector() {
        let drawn = sector(68.0, 172.0, -22.5, 22.5, 1.5);
        // Each arc ends where the straight line to the next one starts, at the same angle side.
        assert!(drawn.outer.to > drawn.outer.from);
        assert!(drawn.inner.to < drawn.inner.from);
        assert!(!drawn.outer.large);
    }

    #[test]
    fn centres_a_child_arc_on_its_slot() {
        let arc = |width, start| ChildArc { width, start };
        assert_eq!(child_arc(0, 8, 3), arc(36.0, -36.0));
        assert_eq!(child_arc(2, 8, 1), arc(36.0, 90.0));
        assert_eq!(child_arc(0, 8, 12).width, 30.0);
    }

    #[test]
    fn hits_with_ring() {
        let ring = Some(Ring { slot: 0, count: 3 });
        for (x, y, ring, expected) in [
            (260.0, 260.0, None, Hit::Hub),
            (260.0, 140.0, None, Hit::Slot(0)),
            (380.0, 260.0, None, Hit::Slot(2)),
            (260.0, 40.0, ring, Hit::Child(1)),
            (260.0, 40.0, None, Hit::Outside),
            (260.0, 84.0, None, Hit::None),
        ] {
            assert_eq!(hit(x, y, 8, ring), expected, "({x}, {y})");
        }
    }

    // Samples along the edges of a box, each checked in polar terms with a margin of 3.
    fn fits(x: f64, y: f64, w: f64, h: f64, mid: f64, half: f64) -> bool {
        [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|i| {
            [0.0, 0.5, 1.0].iter().all(|j| {
                let dx = x - w / 2.0 + w * i - C;
                let dy = y + h * j - C;
                let r = dx.hypot(dy);
                let a = (dx.atan2(-dy) * 180.0) / std::f64::consts::PI;
                let off = (((a - mid + 540.0) % 360.0) - 180.0).abs();
                // 2.5 is half the drawn gap between two children.
                let edge = r * (((half - off) * std::f64::consts::PI) / 180.0).sin() - 2.5;
                (G + 3.0..=OUTER - 3.0).contains(&r) && edge >= 3.0
            })
        })
    }

    #[test]
    fn fits_every_outer_label_and_icon_inside_its_slot() {
        let mut bad = Vec::new();
        for slots in 1..=8 {
            for slot in 0..slots {
                for n in 1..=8 {
                    let arc = child_arc(slot, slots, n);
                    for i in 0..n {
                        let mid = arc.start + i as f64 * arc.width;
                        for chars in 1..=LABEL_MAX {
                            let half = arc.width / 2.0;
                            let end = mid + half - if n > 1 { 0.0 } else { 0.05 };
                            let at = outer_label(mid - half, end, chars);
                            let wide = chars as f64 * CHAR * at.font;
                            let ok = at.font >= 11.0
                                && at.font <= 13.0
                                && fits(at.x, at.text_top, wide, at.font, mid, half)
                                && fits(at.x, at.icon_y - ICON / 2.0, ICON, ICON, mid, half);
                            if !ok {
                                bad.push(format!("{slots}/{slot} {n}/{i} {chars}"));
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(bad, Vec::<String>::new());
    }

    #[test]
    fn every_clipped_label_fits_its_slot_wide_text_too() {
        let labels = [
            "a",
            "Calculator",
            "Windows Terminal",
            "日",
            "日本語のとても長いラベルです",
            "a日本語のとても長い",
            "🎉🎉🎉🎉🎉🎉",
            "abcdefgh🎉jk",
        ];
        for label in labels {
            let chars = label_width(&clip(label, LABEL_MAX));
            assert!((1..=LABEL_MAX).contains(&chars), "{label}: {chars}");
            for slot in 0..8 {
                for n in 1..=8 {
                    let arc = child_arc(slot, 8, n);
                    let half = arc.width / 2.0;
                    for i in 0..n {
                        let mid = arc.start + i as f64 * arc.width;
                        let end = mid + half - if n > 1 { 0.0 } else { 0.05 };
                        let at = outer_label(mid - half, end, chars);
                        let wide = chars as f64 * CHAR * at.font;
                        assert!(
                            fits(at.x, at.text_top, wide, at.font, mid, half),
                            "{label} {slot} {n}/{i}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn keeps_the_full_font_where_the_label_has_room() {
        assert_eq!(outer_label(-18.0, 18.0, 8).font, 13.0);
    }

    // The slate contrast checks. Values from tokens.css and the selected mix from wheel.css.
    const DISC: u32 = 0x1d1d1f;
    const TEXT: u32 = 0xf4f4f5;
    const MIX: f64 = 0.42;

    fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
        let luminance = |[r, g, b]: [f64; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn mix(hue: u32) -> [f64; 3] {
        let (h, d) = (to_oklab(linear(hue)), to_oklab(linear(DISC)));
        let at = |i: usize| h[i] * MIX + d[i] * (1.0 - MIX);
        from_oklab([at(0), at(1), at(2)])
    }

    #[test]
    fn reads_on_the_disc() {
        for hue in HUE {
            assert!(contrast(linear(hue), linear(DISC)) >= 4.5, "{hue:06x}");
        }
    }

    #[test]
    fn text_reads_on_a_selected_sector() {
        for hue in HUE {
            assert!(contrast(linear(TEXT), mix(hue)) >= 4.5, "{hue:06x}");
        }
    }

    #[test]
    fn shades_differ_and_read_on_the_disc() {
        let mut lowest = (f64::MAX, f64::MAX);
        for (slot, hue) in HUE.into_iter().enumerate() {
            assert_eq!(shade(slot, 0, 1), hue);
            for count in 1..=9 {
                let shades: Vec<_> = (0..count).map(|i| shade(slot, i, count)).collect();
                for pair in shades.windows(2) {
                    let step = to_oklab(linear(pair[0]))[0] - to_oklab(linear(pair[1]))[0];
                    assert!(step >= 0.03, "{slot} {count}: {step}");
                }
                for shade in shades {
                    // The rim, the icon and the label on the disc, and the text on the fill of a
                    // selected sector.
                    lowest.0 = lowest.0.min(contrast(linear(shade), linear(DISC)));
                    lowest.1 = lowest.1.min(contrast(linear(TEXT), mix(shade)));
                }
            }
        }
        println!("lowest contrast of a shade: {lowest:.2?}");
        assert!(lowest.0 >= 4.5 && lowest.1 >= 4.5, "{lowest:?}");
    }

    #[test]
    fn fits_every_line_of_the_thin_ring_upright_inside_its_sector() {
        for slots in 1..=8 {
            for slot in 0..slots {
                for n in 1..=9 {
                    let arc = child_arc(slot, slots, n);
                    for i in 0..n {
                        let mid = arc.start + i as f64 * arc.width;
                        let half = arc.width / 2.0;
                        for chars in 1..=LABEL_MAX {
                            let line = thin_line(mid - half, mid + half, chars);
                            assert_eq!(line.chars, chars, "nothing is cut at 9 or fewer");
                            assert!(line.turn.abs() <= 90.0, "{}", line.turn);
                            let wide = chars as f64 * CHAR * THIN_FONT;
                            let boxes = [
                                (-THIN_ICON / 2.0, THIN_ICON / 2.0, THIN_ICON / 2.0),
                                (
                                    line.text_x - line.x - wide / 2.0,
                                    line.text_x - line.x + wide / 2.0,
                                    THIN_FONT / 2.0,
                                ),
                            ];
                            let (sin, cos) = line.turn.to_radians().sin_cos();
                            for (from, to, tall) in boxes {
                                for k in 0..=20 {
                                    for side in [-tall, tall] {
                                        let along = from + (to - from) * f64::from(k) / 20.0;
                                        let dx = line.x + along * cos - side * sin - C;
                                        let dy = line.y + along * sin + side * cos - C;
                                        let r = dx.hypot(dy);
                                        let a = dx.atan2(-dy).to_degrees();
                                        let off =
                                            ((a - mid + 540.0).rem_euclid(360.0) - 180.0).abs();
                                        let edge = r * (half - off).to_radians().sin() - 2.5;
                                        assert!(
                                            (G + 0.4..=THIN - 0.4).contains(&r) && edge >= 0.4,
                                            "{slots}/{slot} {n}/{i} {chars}: {r} {edge}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_narrow_thin_sector_shrinks_the_space_then_the_label() {
        let line = thin_line(-7.5, 7.5, LABEL_MAX);
        assert!(line.chars < LABEL_MAX && line.chars > 0, "{}", line.chars);
        let along = 8.0 + line.chars as f64 * CHAR * 11.0 / 2.0;
        assert!((line.text_x - line.x - along).abs() < 1e-9);
    }

    #[test]
    fn a_thin_ring_is_as_easy_to_hit() {
        assert!((THIN - G - (OUTER - G) / 4.0).abs() < 1e-9);
        let ring = Some(Ring { slot: 0, count: 3 });
        for r in [R + 1.0, THIN + 1.0, OUTER, OUTER + 29.0] {
            let y = (C - r) as f32;
            assert_eq!(hit(C as f32, y, 8, ring), Hit::Child(1), "{r}");
        }
    }

    /// The angles of slot `i` of `slots`, as the painters have them.
    fn slot_angles(i: usize, slots: usize) -> (f64, f64) {
        let width = 360.0 / slots as f64;
        let shave = if slots > 1 { 0.0 } else { 0.05 };
        ((i as f64 - 0.5) * width, (i as f64 + 0.5) * width - shave)
    }

    fn assert_slot(at: &Fitted, a0: f64, a1: f64) {
        assert!(at.font >= 11.0, "{at:?}");
        assert!(slot_holds(at, a0, a1, &mut text_width), "{a0} {a1}: {at:?}");
    }

    fn assert_child(at: &Fitted, a0: f64, a1: f64) {
        assert!(at.font >= 11.0, "{at:?}");
        assert!(
            child_holds(at, a0, a1, &mut text_width),
            "{a0} {a1}: {at:?}"
        );
    }

    #[test]
    fn every_label_stays_inside_its_slice() {
        let defaults = crate::defaults::defaults();
        let slots = defaults.sets.iter().flat_map(|s| s.slots.iter().flatten());
        let mut labels: Vec<String> = slots.map(|s| s.label.clone()).collect();
        labels.extend(
            [
                "Sound as it is",
                "Even loudness",
                "Pages a sheet",
                "Remove info",
                "For sharing",
                "Pneumonoultramicroscopicsilicovolcanoconi",
                "Звук как есть, без изменений",
                "音声をそのまま保存します",
                "الصوت كما هو",
                "ध्वनि जैसी है वैसी",
            ]
            .map(str::to_owned),
        );
        for label in &labels {
            for n in 1..=8 {
                for i in 0..n {
                    let (a0, a1) = slot_angles(i, n);
                    assert_slot(&slot_label(a0, a1, label, &mut text_width), a0, a1);
                    for count in 1..=8 {
                        let arc = child_arc(i, n, count);
                        let (a0, a1) = (arc.start - arc.width / 2.0, arc.start + arc.width / 2.0);
                        assert_child(&ring_label(a0, a1, label, &mut text_width), a0, a1);
                    }
                }
            }
        }
    }

    #[test]
    fn a_short_label_is_where_it_was() {
        for n in 1..=8 {
            for i in 0..n {
                let (a0, a1) = slot_angles(i, n);
                let at = slot_label(a0, a1, "Files", &mut text_width);
                let (x, y) = pt((HUB + 4.0 + R) / 2.0 + R * 0.03, (a0 + a1) / 2.0);
                assert_eq!(
                    (at.x, at.icon_y, at.text_y, at.font, at.text.as_str()),
                    (x, y - 10.0, y + 18.0, 13.0, "Files")
                );
                let arc = child_arc(i, n, 5);
                let (a0, a1) = (arc.start - arc.width / 2.0, arc.start + arc.width / 2.0);
                let at = ring_label(a0, a1, "Files", &mut text_width);
                let was = outer_label(a0, a1, 5);
                assert_eq!(
                    (at.x, at.icon_y, at.text_y, at.font, at.more.as_str()),
                    (was.x, was.icon_y, was.text_y, was.font, "")
                );
            }
        }
    }

    #[test]
    fn a_wide_label_is_broken_at_a_space() {
        let (a0, a1) = slot_angles(0, 8);
        let at = slot_label(a0, a1, "Sound as it is", &mut text_width);
        assert_eq!(
            (at.text.as_str(), at.more.as_str(), at.font),
            ("Sound", "as it is", 13.0)
        );
    }

    fn assert_hub(name: &str) -> HubName {
        let at = hub_name(name, &mut text_width);
        for (text, y) in [(&at.text, at.text_y), (&at.more, at.more_y)] {
            if !text.is_empty() {
                let (half, dy) = (text_width(text, at.font) / 2.0, y - C);
                for edge in [dy - at.font * 0.8, dy + at.font * 0.2] {
                    assert!(half.hypot(edge) <= HUB - MARGIN + 1e-9, "{name}: {at:?}");
                }
            }
        }
        // The file name above ends at -13.4; the small line below stays inside the hub.
        assert!(at.text_y - at.font * 0.8 - C >= -13.4, "{at:?}");
        assert!(at.low_y + 0.2 * HUB_LOW_FONT - C < HUB - MARGIN, "{at:?}");
        assert!(at.font >= 11.0, "{at:?}");
        at
    }

    #[test]
    fn a_name_in_the_hub_stays_inside_it() {
        for name in ["Files", "Subtitles", "Scroll mode"] {
            let at = assert_hub(name);
            assert_eq!(
                (
                    at.text.as_str(),
                    at.more.as_str(),
                    at.font,
                    at.text_y,
                    at.low_y
                ),
                (name, "", 18.0, C + 6.0, C + 27.0)
            );
        }
        let at = assert_hub("Sound as it is");
        assert_eq!(
            (at.text.as_str(), at.more.as_str(), at.font),
            ("Sound", "as it is", 18.0)
        );
        let defaults = crate::defaults::defaults();
        for slot in defaults.sets.iter().flat_map(|s| s.slots.iter().flatten()) {
            assert_hub(&slot.label);
        }
        for name in [
            "Pneumonoultramicroscopicsilicovolcanoconi",
            "Looks and prints grey; colour data stays",
            "Звук как есть, без изменений",
            "音声をそのまま保存します",
            "الصوت كما هو",
            "ध्वनि जैसी है वैसी",
        ] {
            assert_hub(name);
        }
    }
}
