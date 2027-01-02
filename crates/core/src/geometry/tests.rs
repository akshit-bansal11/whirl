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
