use serde_json::Value;

use super::*;

const RED: &str = "#ff0000";
const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8" fill="#f00"/></svg>"##;

fn icon(input: &str) -> Value {
    let out = resolve(input.as_bytes()).unwrap_or_else(|e| panic!("{}: {input}", e.0));
    serde_json::from_str(&out).expect("JSON")
}

fn refused(input: &[u8]) -> String {
    match resolve(input) {
        Ok(out) => panic!("accepted: {out}"),
        Err(e) => e.0,
    }
}

fn svg(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
}

/// Left, top, right, bottom of everything drawn.
fn bounds(value: &Value) -> [f32; 4] {
    let mut all = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for path in value["paths"].as_array().expect("paths") {
        let d = path["d"]
            .as_str()
            .expect("d")
            .replace(['M', 'L', 'C', 'Z'], " ");
        let numbers: Vec<f32> = d
            .split_whitespace()
            .map(|n| n.parse().expect("number"))
            .collect();
        for pair in numbers.as_chunks::<2>().0 {
            all = [
                all[0].min(pair[0]),
                all[1].min(pair[1]),
                all[2].max(pair[0]),
                all[3].max(pair[1]),
            ];
        }
    }
    all
}

fn near(a: [f32; 4], b: [f32; 4]) {
    assert!(
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05),
        "{a:?} {b:?}"
    );
}

fn is_the_square(input: &str) {
    let value = icon(input);
    assert_eq!(value["paths"][0]["color"], RED, "{input}");
    assert_eq!(value["own"], false);
    near(bounds(&value), [2.4, 2.4, 21.6, 21.6]);
}

fn to_base64(bytes: &[u8]) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes
        .chunks(3)
        .flat_map(|c| {
            let n = c
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
            (0..4).map(move |i| {
                if i <= c.len() {
                    char::from(SET[(n >> (18 - 6 * i) & 63) as usize])
                } else {
                    '='
                }
            })
        })
        .collect()
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut packed = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0];
    packed.extend(miniz_oxide::deflate::compress_to_vec(bytes, 6));
    packed.extend([0; 8]);
    packed
}

#[test]
fn accepts_file_bytes_in_each_encoding() {
    is_the_square(SQUARE);
    is_the_square(&format!(
        "\u{feff}<?xml version=\"1.0\"?>\n<!-- <svg> -->\n{SQUARE}"
    ));
    let little: Vec<u8> = SQUARE.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let big: Vec<u8> = SQUARE.encode_utf16().flat_map(u16::to_be_bytes).collect();
    for wide in [little, big] {
        let marked: Vec<u8> = if wide[0] == 0 {
            [vec![0xfe, 0xff], wide.clone()].concat()
        } else {
            [vec![0xff, 0xfe], wide.clone()].concat()
        };
        for bytes in [wide, marked] {
            assert_eq!(resolve(&bytes).ok(), resolve(SQUARE.as_bytes()).ok());
        }
    }
    assert_eq!(
        resolve(&gzip(SQUARE.as_bytes())).ok(),
        resolve(SQUARE.as_bytes()).ok()
    );
}

#[test]
fn accepts_svg_inside_html() {
    is_the_square(&format!(
        "<!doctype html><html><body><p>a</p>{SQUARE}<svg></svg></body></html>"
    ));
    is_the_square(&format!("Here it is: {SQUARE}"));
    // HTML leaves marks and namespaces out.
    is_the_square(
        r##"<svg viewbox="0 0 10 10" data-x inkscape:version=1><rect x=1 y=1 width=8 height=8 fill=#f00 /></svg>"##,
    );
}

#[test]
fn accepts_jsx() {
    is_the_square(
        r##"export const I = () => (
        <svg className="h-6" viewBox={"0 0 10 10"} width={24} height={size} {...props}>
          {/* a square */}
          <rect x={1} y={1} width={8} height={8} fill={'#f00'} />
        </svg>);"##,
    );
    let value = icon(
        r#"<svg viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={4} strokeLinecap="round"><path d="M4 12h16"/></svg>"#,
    );
    near(bounds(&value), [2.0, 10.0, 22.0, 14.0]);
}

#[test]
fn accepts_data_uris_base64_and_percent() {
    let coded = to_base64(SQUARE.as_bytes());
    let percent: String = SQUARE.bytes().map(|b| format!("%{b:02X}")).collect();
    is_the_square(&format!("data:image/svg+xml;base64,{coded}"));
    is_the_square(&format!(
        "background: url(\"data:image/svg+xml,{percent}\");"
    ));
    is_the_square(&format!("data:image/svg+xml;utf8,{SQUARE}"));
    is_the_square(&format!("<img src='data:image/svg+xml;base64,{coded}'>"));
    is_the_square(&coded);
    is_the_square(&percent);
}

#[test]
fn accepts_missing_namespace_viewbox_and_odd_sizes() {
    let rect = r##"<rect x="1" y="1" width="8" height="8" fill="#f00"/>"##;
    is_the_square(&format!(r#"<svg viewBox="0 0 10 10">{rect}</svg>"#));
    is_the_square(&format!(r#"<svg width="10" height="10">{rect}</svg>"#));
    is_the_square(&format!(
        r#"<svg width="100%" height="1em" viewBox="0 0 10 10">{rect}</svg>"#
    ));
    // Neither a viewBox nor a size that means anything: the drawing's bounds with a margin.
    for head in ["<svg>", r#"<svg width="100%" height="2em">"#] {
        near(
            bounds(&icon(&format!("{head}{rect}</svg>"))),
            [2.0, 2.0, 22.0, 22.0],
        );
    }
}

#[test]
fn accepts_a_bare_path() {
    for text in ["M0 0H10V10H0Z", "d=\"M0 0H10V10H0Z\"", "'m0 0h10v10h-10z';"] {
        near(bounds(&icon(text)), [2.0, 2.0, 22.0, 22.0]);
    }
}

#[test]
fn keeps_the_viewbox_only_when_the_drawing_sits_in_it() {
    // Well inside: the margins stay as drawn.
    near(
        bounds(&icon(&svg(r#"<rect x="6" y="6" width="12" height="12"/>"#))),
        [6.0, 6.0, 18.0, 18.0],
    );
    // A small drawing inside it stays small.
    near(
        bounds(&icon(&svg(r#"<rect x="1" y="1" width="4" height="4"/>"#))),
        [1.0, 1.0, 5.0, 5.0],
    );
    // Over the edge by more than 2 %: the drawing's bounds.
    for rect in [
        r#"<rect x="20" y="0" width="30" height="30"/>"#,
        r#"<rect x="0" y="0" width="25" height="25"/>"#,
    ] {
        near(bounds(&icon(&svg(rect))), [2.0, 2.0, 22.0, 22.0]);
    }
    // By less: the viewBox, with room for what reaches over.
    near(
        bounds(&icon(&svg(
            r#"<rect x="6" y="6" width="18.4" height="12"/>"#,
        ))),
        [6.19, 6.19, 24.0, 17.81],
    );
    // What a browser would not show goes, unless it is all there is.
    let off = r#"<rect x="40" y="40" width="8" height="8"/>"#;
    let some = icon(&svg(&format!(
        r#"<rect x="6" y="6" width="12" height="12"/>{off}"#
    )));
    assert_eq!(some["paths"].as_array().map(Vec::len), Some(1));
    near(bounds(&some), [6.0, 6.0, 18.0, 18.0]);
    near(bounds(&icon(&svg(off))), [2.0, 2.0, 22.0, 22.0]);
    // Proportions are kept and the drawing is centred.
    near(
        bounds(&icon(r#"<svg><rect width="40" height="10"/></svg>"#)),
        [2.0, 9.5, 22.0, 14.5],
    );
}

#[test]
fn outlines_strokes_and_keeps_fill_rules() {
    let stroked = icon(&svg(
        r#"<path d="M4 4L20 4" fill="none" stroke="black" stroke-width="2"/>"#,
    ));
    near(bounds(&stroked), [4.0, 3.0, 20.0, 5.0]);
    assert!(
        stroked["paths"][0]["d"]
            .as_str()
            .is_some_and(|d| d.ends_with('Z'))
    );
    let dashed = icon(&svg(
        r#"<path d="M2 12H22" stroke="black" stroke-width="2" stroke-dasharray="4 4"/>"#,
    ));
    assert_eq!(
        dashed["paths"][0]["d"]
            .as_str()
            .map(|d| d.matches('M').count()),
        Some(3)
    );
    let filled = icon(&svg(r#"<path d="M4 4H20V20H4Z"/>"#));
    assert_eq!(filled["paths"].as_array().map(Vec::len), Some(1));
    assert_eq!(filled["paths"][0]["rule"], "nonzero");
    let holed = icon(&svg(
        r#"<path fill-rule="evenodd" d="M4 4H20V20H4ZM8 8H16V16H8Z"/>"#,
    ));
    assert_eq!(holed["paths"][0]["rule"], "evenodd");
}

#[test]
fn resolves_transforms_uses_classes_and_text() {
    let nested = icon(&svg(
        r#"<g transform="translate(6 6)"><g transform="scale(2)"><rect width="6" height="6"/></g></g>"#,
    ));
    near(bounds(&nested), [6.0, 6.0, 18.0, 18.0]);
    let used = icon(&svg(
        r##"<defs><rect id="r" width="8" height="16"/></defs><use href="#r" x="4" y="4"/><use href="#r" x="12" y="4"/>"##,
    ));
    near(bounds(&used), [4.0, 4.0, 20.0, 20.0]);
    let classed = icon(&svg(
        r#"<style>.a{fill:#00ff00}</style><rect class="a" x="4" y="4" width="16" height="16"/>"#,
    ));
    assert_eq!(classed["paths"][0]["color"], "#00ff00");
    let written = icon(&svg(
        r#"<text x="2" y="20" font-size="22" font-family="Arial">W</text>"#,
    ));
    assert!(
        written["paths"][0]["d"]
            .as_str()
            .is_some_and(|d| d.contains('L'))
    );
}

#[test]
fn takes_the_middle_of_a_gradient_and_sees_two_colours() {
    let gradient = icon(&svg(
        r##"<linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fe0000" stop-opacity="0.5"/></linearGradient><rect width="24" height="24" fill="url(#g)"/>"##,
    ));
    assert_eq!(gradient["paths"][0]["color"], "#7f0000");
    assert_eq!(gradient["paths"][0]["alpha"], 0.75);
    assert_eq!(gradient["own"], false);
    let two = icon(&svg(
        r##"<rect width="12" height="24" fill="#f00"/><rect x="12" width="12" height="24" fill="currentColor"/>"##,
    ));
    assert_eq!(two["own"], true);
    assert_eq!(two["paths"][1]["color"], "#f4f4f5");
}

#[test]
fn refuses_what_is_not_an_svg() {
    for input in [
        "",
        "hello",
        "<html><body/></html>",
        "<svg",
        "<svg><rect></svg>",
        "Mail me",
    ] {
        assert_eq!(refused(input.as_bytes()), "This is not an SVG", "{input}");
    }
    assert_eq!(
        refused(&[0x89, b'P', b'N', b'G', 0xff, 0xff]),
        "This is not an SVG"
    );
}

#[test]
fn refuses_an_empty_or_invisible_drawing() {
    for body in [
        "",
        r#"<rect width="9" height="9" fill="none"/>"#,
        r#"<rect width="9" height="9" opacity="0"/>"#,
        r#"<rect width="9" height="9" visibility="hidden"/>"#,
        r#"<path d="M1 1L9 9"/>"#,
    ] {
        assert_eq!(
            refused(svg(body).as_bytes()),
            "This SVG has nothing to draw",
            "{body}"
        );
    }
}

#[test]
fn refuses_only_a_photo_inside() {
    let photo = svg(r#"<image href="data:image/png;base64,iVBORw0KGgo=" width="24" height="24"/>"#);
    assert_eq!(
        refused(photo.as_bytes()),
        "This SVG only holds a photo, which cannot be an icon"
    );
}

#[test]
fn refuses_a_web_link() {
    for input in [
        "https://example.com/a.svg",
        "  HTTP://example.com/a.svg\n",
        "www.example.com/a.svg",
    ] {
        assert_eq!(
            refused(input.as_bytes()),
            "Paste the SVG itself or choose the file"
        );
    }
}

const LARGE: &str = "This SVG is too large or complicated for an icon";

#[test]
fn refuses_too_much() {
    let long = svg(&" ".repeat(MAX_IN));
    assert_eq!(refused(long.as_bytes()), LARGE);
    assert_eq!(refused(&gzip(long.as_bytes())), LARGE);
    let many = svg(&r#"<rect width="9" height="9"/>"#.repeat(MAX_PATHS + 1));
    assert_eq!(refused(many.as_bytes()), LARGE);
    let detailed = svg(&format!(r#"<path d="M0 0{}Z"/>"#, "L9 1L1 9".repeat(6_000)));
    assert_eq!(refused(detailed.as_bytes()), LARGE);
    let letters = svg(&format!("<text>{}</text>", "a".repeat(20_001)));
    assert_eq!(refused(letters.as_bytes()), LARGE);
}

#[test]
fn hostile_inputs_end_inside_the_limits() {
    let start = std::time::Instant::now();
    let deep = svg(&"<g>".repeat(200_000));
    assert_eq!(refused(deep.as_bytes()), LARGE);
    let entities: String = (1..10)
        .map(|i| format!("<!ENTITY a{i} \"{}\">", format!("&a{};", i - 1).repeat(10)))
        .collect();
    let bomb = format!(
        r#"<!DOCTYPE svg [<!ENTITY a0 "aaaaaaaaaa">{entities}]><svg viewBox="0 0 9 9"><text>&a9;</text></svg>"#
    );
    refused(bomb.as_bytes());
    let markup = r#"<!DOCTYPE svg [<!ENTITY g "<g><g/></g>">]><svg>&g;</svg>"#;
    assert_eq!(refused(markup.as_bytes()), LARGE);
    let mut uses = String::from(r#"<defs><rect id="u0" width="9" height="9"/>"#);
    for level in 1..10 {
        let ten = format!(r##"<use href="#u{}"/>"##, level - 1).repeat(10);
        uses.push_str(&format!(r#"<g id="u{level}">{ten}</g>"#));
    }
    uses.push_str(r##"</defs><use href="#u9"/>"##);
    // The reader may stop at its limit, or give up on the uses and find nothing.
    let said = refused(svg(&uses).as_bytes());
    assert!(
        [LARGE, "This SVG has nothing to draw"].contains(&said.as_str()),
        "{said}"
    );
    // Numbers no screen has, and ones that are none. Whatever comes out is on the grid.
    for body in [
        r#"<rect width="1e38" height="1e38"/>"#,
        r#"<rect width="9" height="9" transform="scale(1e30)"/>"#,
        r#"<path d="M0 0L1e999 1L1 1e999Z"/>"#,
        r#"<path d="M NaN NaN L 9 9 L 1 9 Z"/>"#,
        r#"<rect width="NaN" height="inf"/>"#,
        r#"<path d="M0 0H9V9Z" stroke="red" stroke-width="1e38" stroke-dasharray="1e-30"/>"#,
    ] {
        if let Ok(out) = resolve(svg(body).as_bytes()) {
            let value: Value = serde_json::from_str(&out).expect("JSON");
            let all = bounds(&value);
            assert!(
                all.iter().all(|v| (-24.0..=48.0).contains(v)),
                "{body}: {all:?}"
            );
        }
    }
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

/// The part of the grid that the curves of `value` reach, control points left aside.
fn reach(value: &Value) -> [f32; 4] {
    let mut builder = tiny_skia::PathBuilder::new();
    for path in value["paths"].as_array().expect("paths") {
        let mut d = path["d"].as_str().expect("d").to_owned();
        for command in ['M', 'L', 'C', 'Z'] {
            d = d.replace(command, &format!(" {command} "));
        }
        let mut words = d.split_whitespace();
        while let Some(command) = words.next() {
            let mut n = || -> f32 { words.next().and_then(|w| w.parse().ok()).expect("number") };
            match command {
                "M" => builder.move_to(n(), n()),
                "L" => builder.line_to(n(), n()),
                "C" => builder.cubic_to(n(), n(), n(), n(), n(), n()),
                _ => builder.close(),
            }
        }
    }
    let b = builder
        .finish()
        .and_then(|p| p.compute_tight_bounds())
        .expect("bounds");
    [b.left(), b.top(), b.right(), b.bottom()]
}

fn inside(value: &Value) -> bool {
    let [left, top, right, bottom] = reach(value);
    left >= -0.01 && top >= -0.01 && right <= 24.01 && bottom <= 24.01
}

#[test]
fn nothing_is_drawn_outside_the_square_in_any_form() {
    let over = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="2" y="2" width="20" height="8.1" fill="#f00"/></svg>"##;
    let coded = to_base64(over.as_bytes());
    let percent: String = over.bytes().map(|b| format!("%{b:02X}")).collect();
    let wide: Vec<u8> = over.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut forms: Vec<Vec<u8>> = [
        over.to_owned(),
        format!("<html><body>{over}</body></html>"),
        format!("data:image/svg+xml;base64,{coded}"),
        format!("data:image/svg+xml,{percent}"),
        coded,
        percent,
        r#"<svg viewBox={"0 0 10 10"}><rect x={-3} width={16} height={10.1} /></svg>"#.to_owned(),
        r#"<svg width="10" height="10"><rect width="30" height="4"/></svg>"#.to_owned(),
        r#"<svg><rect x="-50" width="90" height="4"/></svg>"#.to_owned(),
        "M-40 -40H90V7H-40Z".to_owned(),
        svg(r#"<g transform="scale(3) rotate(30)"><rect width="20" height="9"/></g>"#),
        svg(r#"<path d="M2 12Q12 -30 22 12" fill="none" stroke="red" stroke-width="9"/>"#),
        svg(r#"<text x="3" y="20" font-family="Arial" font-size="22">Wh</text>"#),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect();
    forms.push(gzip(over.as_bytes()));
    forms.push(wide);
    for input in forms {
        let shown = String::from_utf8_lossy(&input).into_owned();
        let out = resolve(&input).unwrap_or_else(|e| panic!("{}: {shown}", e.0));
        let value: Value = serde_json::from_str(&out).expect("JSON");
        assert!(inside(&value), "{shown}: {:?}", reach(&value));
    }
}

/// Both letters are there, and inside the square.
#[test]
fn text_over_the_edge_keeps_every_letter() {
    let written = icon(&svg(
        r#"<text x="3" y="20" font-family="Arial" font-size="22">Wh</text>"#,
    ));
    let d: String = written["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .filter_map(|p| p["d"].as_str())
        .collect();
    assert_eq!(d.matches('M').count(), 2, "{d}");
    assert!(inside(&written));
    let [left, _, right, _] = reach(&written);
    assert!((right - left - 20.0).abs() < 0.1, "{left} {right}");
}

#[test]
fn braces_that_never_close_end_inside_no_character() {
    for text in ["<svg a={é", "<svg a={", "<svg a='é", "<svg a={\"é"] {
        assert!(resolve(text.as_bytes()).is_err(), "{text}");
    }
}

#[test]
fn fonts_are_read_only_for_letters_and_before_the_drawing_starts() {
    let steps = |svg: &str| {
        let steps = std::cell::RefCell::new(Vec::new());
        let _ = resolve_with(
            svg.as_bytes(),
            |_, _| steps.borrow_mut().push("fonts"),
            || steps.borrow_mut().push("drawing"),
        );
        steps.into_inner()
    };
    let letters = r#"<svg viewBox="0 0 24 24"><text y="20">W</text></svg>"#;
    assert_eq!(steps(letters), ["fonts", "drawing"]);
    let shape = r#"<svg viewBox="0 0 24 24"><path d="M1 1H9V9Z"/></svg>"#;
    assert_eq!(steps(shape), ["drawing"]);
}

#[cfg(windows)]
/// How many faces `body` of a drawing gets, and whether `family` is among them.
fn faces(body: &str, family: &str) -> (usize, bool) {
    let svg = format!(r#"<svg viewBox="0 0 24 24">{body}</svg>"#);
    let mut got = (0, false);
    let _ = resolve_with(
        svg.as_bytes(),
        |options, document| {
            load_fonts(options, document);
            let query = usvg::fontdb::Query {
                families: &[usvg::fontdb::Family::Name(family)],
                ..Default::default()
            };
            got = (options.fontdb.len(), options.fontdb.query(&query).is_some());
        },
        || {},
    );
    got
}

#[cfg(windows)]
fn text(family: &str, letters: &str) -> String {
    format!(r#"<text y="20" font-family="{family}">{letters}</text>"#)
}

#[cfg(windows)]
#[test]
fn the_first_fonts_are_enough_for_their_names_and_letters() {
    for family in ["Arial", "sans-serif", "monospace", "'Segoe UI', serif"] {
        let latin_greek_cyrillic = "Wh \u{3a9} \u{416}";
        assert_eq!(
            faces(&text(family, latin_greek_cyrillic), "Arial"),
            (16, true),
            "{family}"
        );
    }
}

#[cfg(windows)]
#[test]
fn another_name_is_found_among_all_the_fonts() {
    let styled = r#"<style>text { font-family: Verdana }</style><text y="20">W</text>"#;
    for (body, family) in [
        (text("Verdana", "W"), "Verdana"),
        (styled.to_owned(), "Verdana"),
        (
            r#"<text y="20" style="font-family:Wingdings">W</text>"#.to_owned(),
            "Wingdings",
        ),
    ] {
        let (count, found) = faces(&body, family);
        assert!(count > 16 && found, "{body}: {count}");
    }
}

#[cfg(windows)]
#[test]
fn a_letter_the_first_fonts_lack_reads_them_all() {
    // Japanese and Hindi.
    for letters in ["\u{3042}", "\u{939}"] {
        assert!(faces(&text("Arial", letters), "Arial").0 > 16, "{letters}");
    }
}

#[cfg(windows)]
#[test]
fn too_many_names_are_not_compared() {
    let names: Vec<String> = (0..65).map(|i| format!("Arial {i}")).collect();
    assert!(faces(&text(&names.join(","), "W"), "Arial").0 > 16);
}
