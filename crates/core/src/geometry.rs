//! The wheel's shape, in wheel units: a 520 x 520 square. Angles are degrees, 0 = up, clockwise.
//! It matches `src/wheel/geometry.ts` number for number, so it computes in `f64`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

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

/// How far from a page mark its hit reaches.
pub const MARK: f64 = 10.0;

/// The centres of `count` page marks, low in the hub.
pub fn page_marks(count: usize) -> impl Iterator<Item = (f64, f64)> {
    let first = C - (count.saturating_sub(1)) as f64 * MARK;
    (0..count).map(move |i| (first + i as f64 * 2.0 * MARK, C + 46.0))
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

fn inside(rect: Rect, a0: f64, a1: f64) -> bool {
    let Rect {
        left,
        top,
        right,
        bottom,
    } = rect;
    // The point of the box nearest the centre clears the inner edge.
    let near = (C.max(left).min(right) - C).hypot(C.max(top).min(bottom) - C);
    if near < G + MARGIN {
        return false;
    }
    [(left, top), (right, top), (left, bottom), (right, bottom)]
        .iter()
        .all(|&(x, y)| {
            let dx = x - C;
            let dy = y - C;
            // Distance clockwise past the edge that starts at `deg`.
            let past = |deg: f64| {
                let t = (deg * std::f64::consts::PI) / 180.0;
                dx * t.cos() + dy * t.sin()
            };
            dx.hypot(dy) <= OUTER - MARGIN && past(a0) >= SIDE && past(a1) <= -SIDE
        })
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

    fn linear(rgb: u32) -> [f64; 3] {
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

    fn to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        [
            0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
        ]
    }

    fn from_oklab([light, a, b]: [f64; 3]) -> [f64; 3] {
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.291485548 * b).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
        ]
    }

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
}
