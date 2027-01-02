//! The wheel's shape, in wheel units: a 520 x 520 square. Angles are degrees, 0 = up, clockwise.
//! It matches `src/wheel/geometry.ts` number for number, so it computes in `f64`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use crate::config::SLOTS;
use crate::wheel_state::{clip, label_width};

pub const SIZE: f64 = 520.0;
pub const C: f64 = 260.0;
pub const OUTER: f64 = 257.0;
pub const R: f64 = 172.19;
pub const HUB: f64 = 64.25;
pub const G: f64 = 177.84;

/// One colour per slot position, as `0xRRGGBB`.
pub const HUE: [u32; SLOTS] = [
    0xf2b632, 0x35c3cf, 0xa98af5, 0x7ac83c, 0x2fbf9a, 0xf0883c, 0xf4655d, 0x8b8df6, 0xf277c6,
    0x4fa8f0,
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
    /// A page mark in the hub.
    Page(usize),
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

const MARK_Y: f64 = 46.0;
/// How high the band is, around the marks, in which one of them is hit.
const MARK_HIT: f64 = 24.0;
const MARK_GAP: f64 = 24.0;
const MARK_SPAN: f64 = 84.0;

/// The centres of `count` page marks, low in the hub. Nothing for fewer than two.
pub fn page_marks(count: usize) -> impl Iterator<Item = (f64, f64)> {
    let shown = if count < 2 { 0 } else { count };
    let gap = if count < 2 {
        0.0
    } else {
        MARK_GAP.min(MARK_SPAN / (count - 1) as f64)
    };
    let first = C - (shown.saturating_sub(1)) as f64 * gap / 2.0;
    (0..shown).map(move |i| (first + i as f64 * gap, C + MARK_Y))
}

/// Half the width and half the height of a page mark. The open page's is a pill, twice as wide
/// as the others, so that it differs in shape as well as in colour.
pub fn page_mark_half(open: bool) -> (f64, f64) {
    (if open { 7.0 } else { 3.5 }, 3.5)
}

/// The page mark under `(x, y)`: inside the hub, in the band around the marks, the one nearest
/// in `x`.
pub fn page_at(count: usize, x: f32, y: f32) -> Option<usize> {
    if count < 2 {
        return None;
    }
    let (x, y) = (f64::from(x), f64::from(y));
    if (x - C).hypot(y - C) >= HUB || (y - C - MARK_Y).abs() > MARK_HIT / 2.0 {
        return None;
    }
    page_marks(count)
        .enumerate()
        .min_by(|(_, (ax, _)), (_, (bx, _))| (x - ax).abs().total_cmp(&(x - bx).abs()))
        .map(|(i, _)| i)
}

/// How large the user has the text and the icons, as a part of the usual size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub text: f64,
    pub icon: f64,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            text: 1.0,
            icon: 1.0,
        }
    }
}

impl Sizes {
    fn usual(self) -> bool {
        self == Self::default()
    }

    /// The fonts to try: the user's size of the usual three.
    fn fonts(self) -> [f64; 3] {
        FONTS.map(|font| font * self.text)
    }

    /// Smaller fonts, for when enlarged text does not fit: never under the usual smallest.
    fn spare_fonts(self) -> impl Iterator<Item = f64> {
        let least = self.fonts()[FONTS.len() - 1];
        FONTS.into_iter().filter(move |&font| font < least)
    }

    /// The icon sizes a ring may take, as a part of the usual one, largest first: from the
    /// user's down to three quarters.
    fn icons(self) -> impl Iterator<Item = f64> {
        let steps = ((self.icon - 0.75) / 0.05).round().max(0.0) as u32;
        (0..=steps).map(move |step| self.icon - 0.05 * f64::from(step))
    }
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
    /// The side of the icon.
    pub icon: f64,
}

/// How wide a text is at a font size, when nothing better than the wheel font is known.
pub fn text_width(text: &str, font: f64) -> f64 {
    label_width(text) as f64 * CHAR * font
}

type Measure<'a> = &'a mut dyn FnMut(&str, f64) -> f64;

/// The boxes of the lines, or `false` when one of them or the icon leaves the room.
fn holds(room: &Room, at: &Fitted, width: Measure<'_>) -> bool {
    let icon = at.icon;
    let square = Rect {
        left: at.x - icon / 2.0,
        top: at.icon_y - icon / 2.0,
        right: at.x + icon / 2.0,
        bottom: at.icon_y + icon / 2.0,
    };
    // The icon first: it costs no measuring.
    if !room.holds(square) {
        return false;
    }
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
}

/// Whether all of an inner slot's icon and label is inside the slot between `a0` and `a1`.
pub fn slot_holds(at: &Fitted, a0: f64, a1: f64, width: Measure<'_>) -> bool {
    // Half of the drawn gap of 1.5, plus the margin.
    let room = Room::new(HUB + 4.0 + MARGIN, R - MARGIN, 0.75 + MARGIN, a0, a1);
    holds(&room, at, width)
}

/// The same for a child of the second level.
pub fn child_holds(at: &Fitted, a0: f64, a1: f64, width: Measure<'_>) -> bool {
    let room = Room::new(G + MARGIN, OUTER - MARGIN, SIDE, a0, a1);
    holds(&room, at, width)
}

/// The outer edge of the third level: three quarters of the ring's height.
pub const OPTION_OUTER: f64 = G + (OUTER - G) * 0.75;
// The lower sector has less to give away at its edges.
const OPTION_MARGIN: f64 = 1.5;

/// The same for an option of the third level.
pub fn option_holds(at: &Fitted, a0: f64, a1: f64, width: Measure<'_>) -> bool {
    let room = Room::new(
        G + OPTION_MARGIN,
        OPTION_OUTER - OPTION_MARGIN,
        SIDE,
        a0,
        a1,
    );
    holds(&room, at, width)
}

/// An icon over one or two lines, the block centred on `(x, y)`.
fn stack((x, y): (f64, f64), text: &str, more: &str, font: f64, icon: f64) -> Fitted {
    let line = font + LEADING;
    let below = if more.is_empty() { 0.0 } else { line };
    let top = -(icon + ICON_GAP + font + below) / 2.0;
    Fitted {
        icon,
        x,
        icon_y: y + top + icon / 2.0,
        text_y: y + top + icon + ICON_GAP + font * 0.8,
        line,
        font,
        text: text.to_owned(),
        more: more.to_owned(),
    }
}

/// An option of the third level between `a0` and `a1`: icon over label, as on the second. It is
/// only moved in or out from the middle, which keeps the search short.
pub fn option_label(a0: f64, a1: f64, label: &str, width: Measure<'_>) -> Fitted {
    option_label_sized(a0, a1, label, Sizes::default(), width)
}

/// [`option_label`] in the user's sizes.
pub fn option_label_sized(
    a0: f64,
    a1: f64,
    label: &str,
    sizes: Sizes,
    width: Measure<'_>,
) -> Fitted {
    let icon = ring_icon(Level::Option, a1 - a0, sizes, width);
    let fitted = shrink(label, sizes, width, |text, more, font, width| {
        option_place((a0, a1), (text, more), font, icon, sizes, width)
    });
    fitted.unwrap_or_else(|| {
        let at = pt((G + OPTION_OUTER) / 2.0, (a0 + a1) / 2.0);
        let font = FONTS[FONTS.len() - 1];
        stack(at, &clip(label, 1), "", font, ICON * icon)
    })
}

fn option_place(
    (a0, a1): (f64, f64),
    (text, more): (&str, &str),
    font: f64,
    icon: f64,
    _: Sizes,
    width: Measure<'_>,
) -> Option<Fitted> {
    let mid = (a0 + a1) / 2.0;
    let r = (G + OPTION_OUTER) / 2.0;
    (0..=16).find_map(|step| {
        let out = f64::from((step + 1) / 2) * if step % 2 == 0 { -1.0 } else { 1.0 };
        let at = stack(pt(r + out, mid), text, more, font, ICON * icon);
        option_holds(&at, a0, a1, &mut *width).then_some(at)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Level {
    Slot,
    Ring,
    Option,
}

type Place = fn((f64, f64), (&str, &str), f64, f64, Sizes, Measure<'_>) -> Option<Fitted>;

/// What a slice must have room for beside the icon: a name cut to four letters.
const STAND_IN: &str = "Abcd\u{2026}";

/// The one icon size of a ring whose slices are `span` degrees wide, as a part of the usual one:
/// the largest, up to the setting, at which such a slice holds it over a short label at the
/// smallest font, wherever on the wheel it lies. No name changes it, so neither does a page.
fn ring_icon(level: Level, span: f64, sizes: Sizes, width: Measure<'_>) -> f64 {
    if sizes.usual() {
        return 1.0;
    }
    type Key = (Level, i64, u64, u64, u64);
    static CACHE: LazyLock<Mutex<HashMap<Key, f64>>> = LazyLock::new(Mutex::default);
    let font = sizes.fonts()[FONTS.len() - 1].min(FONTS[FONTS.len() - 1]);
    let wide = width(STAND_IN, font);
    let tenths = (span * 10.0).round();
    let key = (
        level,
        tenths as i64,
        sizes.text.to_bits(),
        sizes.icon.to_bits(),
        wide.to_bits(),
    );
    let cache = || CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let known = cache().get(&key).copied();
    if let Some(icon) = known {
        return icon;
    }
    let place: Place = match level {
        Level::Slot => slot_place,
        Level::Ring => ring_place,
        Level::Option => option_place,
    };
    let half = tenths / 20.0;
    let least = sizes.icons().last().unwrap_or(sizes.icon);
    let icon = sizes
        .icons()
        .find(|&icon| {
            (0..120).all(|turn| {
                let mid = f64::from(turn) * 3.0;
                let slice = (mid - half, mid + half);
                let mut width = |_: &str, _: f64| wide;
                place(slice, (STAND_IN, ""), font, icon, sizes, &mut width).is_some()
            })
        })
        .unwrap_or(least);
    cache().insert(key, icon);
    icon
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
/// `place` answers where a pair of lines goes, if anywhere. The icon is the ring's own.
fn shrink(
    label: &str,
    sizes: Sizes,
    width: Measure<'_>,
    mut place: impl FnMut(&str, &str, f64, Measure<'_>) -> Option<Fitted>,
) -> Option<Fitted> {
    let fonts = sizes.fonts();
    let mut font = fonts[fonts.len() - 1];
    for size in fonts.into_iter().chain(sizes.spare_fonts()) {
        font = size;
        if let Some(at) = place(label, "", size, &mut *width) {
            return Some(at);
        }
        if let Some((a, b)) = halves(label, size, &mut *width)
            && let Some(at) = place(&a, &b, size, &mut *width)
        {
            return Some(at);
        }
    }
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
    slot_label_sized(a0, a1, label, Sizes::default(), width)
}

/// [`slot_label`] in the user's sizes. Other sizes may also move the block in or out.
pub fn slot_label_sized(a0: f64, a1: f64, label: &str, sizes: Sizes, width: Measure<'_>) -> Fitted {
    let icon = ring_icon(Level::Slot, a1 - a0, sizes, width);
    let fitted = shrink(label, sizes, width, |text, more, font, width| {
        slot_place((a0, a1), (text, more), font, icon, sizes, width)
    });
    // At the usual size a name of two words that would be cut may be whole further in or out.
    if sizes.usual()
        && let Some(at) = &fitted
        && format!("{} {}", at.text, at.more).trim_end() != label
        && let Some(whole) = slot_moved((a0 + a1) / 2.0, (a0, a1), label, width)
    {
        return whole;
    }
    fitted.unwrap_or_else(|| {
        let font = if sizes.usual() {
            FONTS[0]
        } else {
            FONTS[FONTS.len() - 1]
        };
        let icon = SLOT_ICON * icon;
        slot_at(
            (a0 + a1) / 2.0,
            0.0,
            (&clip(label, 1), ""),
            font,
            icon,
            sizes,
        )
    })
}

/// A name of two words on two lines, moved along the middle of the slot until all of it is inside.
fn slot_moved(mid: f64, (a0, a1): (f64, f64), label: &str, width: Measure<'_>) -> Option<Fitted> {
    let sizes = Sizes::default();
    FONTS.into_iter().find_map(|font| {
        let (a, b) = halves(label, font, &mut *width)?;
        (1..=40).find_map(|step| {
            let out = f64::from((step + 1) / 2) * if step % 2 == 0 { -1.0 } else { 1.0 };
            let at = slot_at(mid, out, (&a, &b), font, SLOT_ICON, sizes);
            slot_holds(&at, a0, a1, &mut *width).then_some(at)
        })
    })
}

/// The block of an inner slot, `out` from its usual place.
fn slot_at(
    mid: f64,
    out: f64,
    (text, more): (&str, &str),
    font: f64,
    icon: f64,
    sizes: Sizes,
) -> Fitted {
    let (r0, r1) = (HUB + 4.0, R);
    let r = (r0 + r1) / 2.0 + r1 * 0.03;
    // How much taller the text is than the one the places below were made for.
    let taller = FONTS[0] * (sizes.text - 1.0);
    let (x, y) = pt(r + out, mid);
    let line = font + LEADING;
    let up = if more.is_empty() { 0.0 } else { line / 2.0 };
    let grow = icon - SLOT_ICON;
    Fitted {
        x,
        icon_y: y - 10.0 - up - taller / 2.0,
        text_y: y + 18.0 - up + grow / 2.0 + taller * 0.3,
        line,
        font,
        text: text.to_owned(),
        more: more.to_owned(),
        icon,
    }
}

fn slot_place(
    (a0, a1): (f64, f64),
    text: (&str, &str),
    font: f64,
    icon: f64,
    sizes: Sizes,
    width: Measure<'_>,
) -> Option<Fitted> {
    let steps: i32 = if sizes.usual() { 0 } else { 40 };
    // The first place is today's, where a short label needs no other look.
    (0..=steps).find_map(|step| {
        let out = f64::from((step + 1) / 2) * if step % 2 == 0 { -1.0 } else { 1.0 };
        let place = slot_at((a0 + a1) / 2.0, out, text, font, SLOT_ICON * icon, sizes);
        slot_holds(&place, a0, a1, &mut *width).then_some(place)
    })
}

/// A child of the second level between `a0` and `a1`. A short label stays where [`outer_label`]
/// puts it; a longer one gets two lines, a smaller font or, at last, is cut.
pub fn ring_label(a0: f64, a1: f64, label: &str, width: Measure<'_>) -> Fitted {
    ring_label_sized(a0, a1, label, Sizes::default(), width)
}

/// [`ring_label`] in the user's sizes.
pub fn ring_label_sized(a0: f64, a1: f64, label: &str, sizes: Sizes, width: Measure<'_>) -> Fitted {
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
            icon: ICON,
        }
    };
    if sizes.usual() && label_width(label) <= LABEL_MAX {
        let at = old(label);
        if child_holds(&at, a0, a1, &mut *width) {
            return at;
        }
    }
    let icon = ring_icon(Level::Ring, a1 - a0, sizes, width);
    let fitted = shrink(label, sizes, width, |text, more, font, width| {
        ring_place((a0, a1), (text, more), font, icon, sizes, width)
    });
    fitted.unwrap_or_else(|| {
        if sizes.usual() {
            return old(&clip(label, LABEL_MAX));
        }
        let at = pt((G + OUTER) / 2.0, (a0 + a1) / 2.0);
        stack(at, &clip(label, 1), "", FONTS[FONTS.len() - 1], ICON * icon)
    })
}

fn ring_place(
    (a0, a1): (f64, f64),
    (text, more): (&str, &str),
    font: f64,
    icon: f64,
    sizes: Sizes,
    width: Measure<'_>,
) -> Option<Fitted> {
    let (px, py) = pt((G + OUTER) / 2.0, (a0 + a1) / 2.0);
    // Another size has many more things to try, so it looks at fewer places.
    let apart = if sizes.usual() { 1 } else { 4 };
    let mut at = stack((px, py), text, more, font, ICON * icon);
    let (icon_y, text_y) = (at.icon_y, at.text_y);
    OFFSETS
        .iter()
        .filter(|(dx, dy)| dx % apart == 0 && dy % apart == 0)
        .find_map(|&(dx, dy)| {
            at.x = px + f64::from(dx);
            at.icon_y = icon_y + f64::from(dy);
            at.text_y = text_y + f64::from(dy);
            child_holds(&at, a0, a1, &mut *width).then(|| at.clone())
        })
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
    hub_name_sized(name, 1.0, width)
}

/// [`hub_name`] in the user's text size. The hub is small, so the name grows and shrinks less
/// than the labels do.
pub fn hub_name_sized(name: &str, text_size: f64, width: Measure<'_>) -> HubName {
    let fonts = HUB_FONTS.map(|font| font * text_size.clamp(0.8, 1.15));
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
    for font in fonts {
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
    let font = fonts[fonts.len() - 1];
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MAX_CHILDREN, MAX_OPTIONS};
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
        for slots in 1..=SLOTS {
            for slot in 0..slots {
                for n in 1..=MAX_CHILDREN {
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
            for slot in 0..SLOTS {
                for n in 1..=MAX_CHILDREN {
                    let arc = child_arc(slot, SLOTS, n);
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
    fn the_third_level_is_as_easy_to_hit() {
        let ring = Some(Ring { slot: 0, count: 3 });
        for r in [R + 1.0, OPTION_OUTER + 1.0, OUTER, OUTER + 29.0] {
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
    fn a_name_of_two_words_is_whole_in_every_one_of_ten_places() {
        for i in 0..SLOTS {
            let (a0, a1) = slot_angles(i, SLOTS);
            let at = slot_label(a0, a1, "Even loudness", &mut text_width);
            assert_slot(&at, a0, a1);
            let shown = format!("{} {}", at.text, at.more);
            assert_eq!(shown.trim_end(), "Even loudness", "{i}");
        }
    }

    #[test]
    fn every_label_stays_inside_its_slice() {
        let defaults = crate::defaults::defaults();
        let slots = defaults.sets.iter().flat_map(|s| s.slots.iter());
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
            for n in 1..=SLOTS {
                for i in 0..n {
                    let (a0, a1) = slot_angles(i, n);
                    assert_slot(&slot_label(a0, a1, label, &mut text_width), a0, a1);
                    for count in 1..=MAX_CHILDREN {
                        let arc = child_arc(i, n, count);
                        let (a0, a1) = (arc.start - arc.width / 2.0, arc.start + arc.width / 2.0);
                        assert_child(&ring_label(a0, a1, label, &mut text_width), a0, a1);
                    }
                }
            }
        }
    }

    /// The corners of what the settings offer, with a font half as wide again as Whirl's own:
    /// nothing leaves its slice on any level.
    #[test]
    fn every_size_keeps_every_label_and_icon_inside_its_slice() {
        let mut wide = |text: &str, font: f64| 1.5 * text_width(text, font);
        let labels = [
            "Go",
            "Screenshot",
            "Sound as it is",
            "Pneumonoultramicroscopic",
        ];
        for (text, icon) in [(0.8, 0.75), (0.8, 1.5), (1.4, 0.75), (1.4, 1.5)] {
            let sizes = Sizes { text, icon };
            for n in 1..=SLOTS {
                let mut seen: HashMap<(u8, usize), f64> = HashMap::new();
                let mut same = |level: u8, count: usize, icon: f64| {
                    let first = *seen.entry((level, count)).or_insert(icon);
                    assert_eq!(first, icon, "{sizes:?} {n} level {level} of {count}");
                };
                // The wheel is the same all round: a few places of it say enough.
                for i in 0..n {
                    let (a0, a1) = slot_angles(i, n);
                    for label in labels {
                        let at = slot_label_sized(a0, a1, label, sizes, &mut wide);
                        assert!(slot_holds(&at, a0, a1, &mut wide), "{sizes:?} {n}: {at:?}");
                        same(1, n, at.icon);
                        for count in [1, 5, MAX_CHILDREN] {
                            let arc = child_arc(i, n, count);
                            let half = arc.width / 2.0;
                            let (a0, a1) = (arc.start - half, arc.start + half);
                            let at = ring_label_sized(a0, a1, label, sizes, &mut wide);
                            same(2, count, at.icon);
                            assert!(
                                child_holds(&at, a0, a1, &mut wide),
                                "{sizes:?} {n} {count}: {at:?}"
                            );
                            let at = option_label_sized(a0, a1, label, sizes, &mut wide);
                            same(3, count, at.icon);
                            assert!(
                                option_holds(&at, a0, a1, &mut wide),
                                "{sizes:?} {n} {count}: {at:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_larger_size_is_larger_where_there_is_room() {
        let (a0, a1) = slot_angles(0, 4);
        let sizes = Sizes {
            text: 1.4,
            icon: 1.5,
        };
        let at = slot_label_sized(a0, a1, "Snip", sizes, &mut text_width);
        assert!((at.font - 13.0 * 1.4).abs() < 1e-9, "{at:?}");
        assert!((at.icon - SLOT_ICON * 1.5).abs() < 1e-9, "{at:?}");
    }

    #[test]
    fn every_option_of_the_third_level_stays_inside_its_lower_slice() {
        assert!((OPTION_OUTER - G - (OUTER - G) * 0.75).abs() < 1e-9);
        let labels = [
            "Files",
            "1080p",
            "192 kbps",
            "Original",
            "Terminal",
            "Calculator",
            "Sound as it is",
            "Pneumonoultramicroscopicsilicovolcanoconi",
            "日本語のとても長いラベルです",
            "Звук как есть, без изменений",
        ];
        let mut cut = Vec::new();
        for n in 1..=SLOTS {
            for slot in 0..n {
                for count in 1..=MAX_CHILDREN {
                    let ring = child_arc(slot, n, count);
                    for child in 0..count {
                        // The child stays where it was, its options follow it.
                        for option in 1..=MAX_OPTIONS {
                            let mid = ring.start + (child + option) as f64 * ring.width;
                            let (a0, a1) = (mid - ring.width / 2.0, mid + ring.width / 2.0);
                            for label in labels {
                                let at = option_label(a0, a1, label, &mut text_width);
                                assert!(at.font >= 11.0, "{at:?}");
                                assert!(
                                    option_holds(&at, a0, a1, &mut text_width),
                                    "{a0} {a1}: {at:?}"
                                );
                                let shown = format!("{} {}", at.text, at.more);
                                if shown.trim_end() != label && label.chars().count() <= 8 {
                                    cut.push(format!("{label} at {mid}: {shown}"));
                                }
                            }
                        }
                    }
                }
            }
        }
        cut.sort();
        cut.dedup();
        assert!(
            cut.is_empty(),
            "{} cut: {:?}",
            cut.len(),
            &cut[..cut.len().min(20)]
        );
    }

    #[test]
    fn every_place_colour_differs_from_its_neighbours_and_reads_on_the_disc() {
        let lab = |hue| to_oklab(linear(hue));
        for n in 2..=SLOTS {
            for i in 0..n {
                let (a, b) = (lab(HUE[i]), lab(HUE[(i + 1) % n]));
                let apart = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
                assert!(apart >= 0.07, "{n}: {i} and the next are {apart}");
            }
        }
        let on_disc = |hue| contrast(linear(hue), linear(DISC));
        let weakest = HUE[..8]
            .iter()
            .map(|&h| on_disc(h))
            .fold(f64::MAX, f64::min);
        for &hue in &HUE[8..] {
            assert!(on_disc(hue) >= weakest, "{hue:06x}");
        }
    }

    #[test]
    fn a_short_label_is_where_it_was() {
        for n in 1..=SLOTS {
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
        for slot in defaults.sets.iter().flat_map(|s| s.slots.iter()) {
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

    #[test]
    fn page_marks_for_two_and_eight_sets_lie_in_the_hub() {
        assert_eq!(page_marks(0).count(), 0);
        assert_eq!(page_marks(1).count(), 0);
        for count in [2, 8] {
            let dots: Vec<_> = page_marks(count).collect();
            assert_eq!(dots.len(), count);
            for &(x, y) in &dots {
                assert_eq!(y, C + 46.0);
                assert!((x - C).hypot(y - C) < HUB, "{count}: ({x}, {y})");
                assert_eq!(
                    page_at(count, x as f32, y as f32),
                    dots.iter().position(|&d| d == (x, y))
                );
            }
            let mid = (dots[0].0 + dots[count - 1].0) / 2.0;
            assert!((mid - C).abs() < 1e-9, "{count}: {mid}");
            let gap = 24.0_f64.min(84.0 / (count - 1) as f64);
            assert!((dots[1].0 - dots[0].0 - gap).abs() < 1e-9);
        }
        assert_eq!(page_at(2, C as f32, (C + 33.9) as f32), None);
        assert_eq!(page_at(2, C as f32, (C + 34.0) as f32), Some(0));
        assert_eq!(page_at(2, C as f32, (C + 58.0) as f32), Some(0));
        assert_eq!(page_at(2, C as f32, (C + 58.1) as f32), None);
        // Between two marks there is no gap.
        assert_eq!(page_at(2, (C - 0.1) as f32, (C + 46.0) as f32), Some(0));
        assert_eq!(page_at(2, (C + 0.1) as f32, (C + 46.0) as f32), Some(1));
        assert_eq!(page_at(2, (C + 20.0) as f32, (C + 40.0) as f32), Some(1));
        assert_eq!(page_at(2, (C + HUB) as f32, (C + 46.0) as f32), None);
        assert_eq!(page_at(1, C as f32, (C + 46.0) as f32), None);
    }
}
