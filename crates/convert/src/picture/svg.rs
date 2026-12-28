//! SVG drawn with `resvg`. Nothing outside the file is read: no linked files, no network.

use std::collections::HashMap;

use resvg::{tiny_skia, usvg};

use super::img::Img;
use crate::Error;

/// Characters that may be drawn, counting every copy that `use` makes.
const MAX_LETTERS: u64 = 20_000;

fn too_much_text() -> Error {
    Error::new("This SVG has too much text")
}

/// The characters a node draws. `inside` says that it lies in a text element.
fn letters<'a>(
    node: usvg::roxmltree::Node<'a, 'a>,
    inside: bool,
    ids: &HashMap<&'a str, usvg::roxmltree::Node<'a, 'a>>,
    known: &mut HashMap<usvg::roxmltree::NodeId, u64>,
    depth: u32,
) -> Result<u64, Error> {
    if node.is_text() {
        let text = node.text().unwrap_or_default();
        return Ok(if inside {
            text.chars().count() as u64
        } else {
            0
        });
    }
    if let Some(&n) = known.get(&node.id()) {
        return Ok(n);
    }
    if depth > 64 {
        return Err(too_much_text());
    }
    let name = node.tag_name().name();
    let inside = inside || name == "text";
    let mut sum = 0u64;
    for child in node.children() {
        sum = sum.saturating_add(letters(child, inside, ids, known, depth + 1)?);
    }
    if name == "use" {
        let target = node
            .attributes()
            .find(|a| a.name() == "href")
            .and_then(|a| ids.get(a.value().strip_prefix('#')?));
        if let Some(&target) = target {
            sum = sum.saturating_add(letters(target, inside, ids, known, depth + 1)?);
        }
    }
    // These are drawn once for each place that asks for them, which can be very often.
    if sum > 0 && matches!(name, "marker" | "pattern") {
        return Err(too_much_text());
    }
    known.insert(node.id(), sum);
    Ok(sum)
}

/// Draws the picture at its own size, at least `at_least` pixels on the long edge.
pub fn draw(file: &[u8], at_least: u32, max_pixels: u64, unpacked: u64) -> Result<Img, Error> {
    let broken = || Error::new("This SVG cannot be read");
    let data = if file.starts_with(&[0x1f, 0x8b]) {
        // The size a gzip file claims; a bomb claims a small one only modulo 4 GB.
        let claimed = file
            .last_chunk::<4>()
            .map_or(0, |b| u64::from(u32::from_le_bytes(*b)));
        if claimed > unpacked.min(64 << 20) || file.len() > 4 << 20 {
            return Err(Error::new("The picture is too large"));
        }
        usvg::decompress_svgz(file).map_err(|_| broken())?
    } else {
        file.to_vec()
    };
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            // An SVG inside an SVG would be read with settings of its own, past the limits here.
            resolve_data: Box::new(|mime, data, options| {
                if mime == "image/svg+xml" {
                    None
                } else {
                    usvg::ImageHrefResolver::default_data_resolver()(mime, data, options)
                }
            }),
        },
        ..Default::default()
    };
    let text = std::str::from_utf8(&data).map_err(|_| broken())?;
    let parsing = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document =
        usvg::roxmltree::Document::parse_with_options(text, parsing).map_err(|_| broken())?;
    let elements = || document.descendants().filter(|n| n.is_element());
    // Reading the fonts of the PC takes a while, so only for a file with letters. A font that is
    // not there is replaced by another one.
    if elements().any(|n| n.tag_name().name() == "text") {
        let ids = elements()
            .filter_map(|n| Some((n.attribute("id")?, n)))
            .collect();
        let drawn = letters(document.root(), false, &ids, &mut HashMap::new(), 0)?;
        if drawn > MAX_LETTERS {
            return Err(too_much_text());
        }
        options.fontdb_mut().load_system_fonts();
    }
    let tree = usvg::Tree::from_xmltree(&document, &options).map_err(|_| broken())?;
    let size = tree.size();
    let scale = (at_least as f32 / size.width().max(size.height())).max(1.0);
    let (w, h) = (
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    );
    if u64::from(w) * u64::from(h) > max_pixels {
        return Err(Error::new("The picture is too large"));
    }
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or_else(broken)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let px = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Ok(Img { w, h, px })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_and_ignores_linked_files() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2" fill="#f00"/><image href="C:\nothing.png" width="4" height="2"/></svg>"##;
        let img = draw(svg, 8, 100, 1 << 20).unwrap();
        assert_eq!((img.w, img.h, img.get(7, 3)), (8, 4, [255, 0, 0, 255]));
        assert!(draw(b"<svg", 1, 100, 100).is_err());
        assert!(draw(svg, 100, 10, 100).is_err());
    }

    fn page(body: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="200" height="60"><rect width="5" height="5"/>{body}</svg>"#
        )
    }

    fn picture(body: &str) -> Result<Img, Error> {
        draw(page(body).as_bytes(), 1, 100_000, 1 << 20)
    }

    #[test]
    fn draws_letters_of_two_scripts_also_with_an_unknown_font() {
        let bare = picture("").unwrap();
        for word in ["Hello", "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}"] {
            for font in ["Arial", "NoSuchFontAnywhere"] {
                let body = format!(
                    r#"<text x="10" y="40" font-size="30" font-family="{font}">{word}</text>"#
                );
                let img = picture(&body).unwrap();
                assert!(img != bare, "{word} in {font} was not drawn");
            }
        }
    }

    #[test]
    fn text_without_end_is_refused() {
        let long = format!("<text>{}</text>", "a".repeat(20_001));
        assert!(picture(&long).is_err());
        // Each level uses the one before ten times.
        let mut bomb = String::from(r#"<defs><text id="a0">aaaaaaaaaa</text>"#);
        for level in 1..8 {
            let uses = format!(r##"<use xlink:href="#a{}"/>"##, level - 1).repeat(10);
            bomb.push_str(&format!(r#"<g id="a{level}">{uses}</g>"#));
        }
        bomb.push_str(r##"</defs><use href="#a7"/>"##);
        assert!(picture(&bomb).is_err());
        assert!(picture(r#"<marker id="m"><text>a</text></marker>"#).is_err());
    }
}
