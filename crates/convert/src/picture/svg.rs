//! SVG drawn with `resvg`. Nothing outside the file is read: no linked files, no network.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use resvg::{tiny_skia, usvg};

use super::img::Img;
use super::meta;
use crate::Error;

/// Characters that may be drawn, counting every copy that `use` makes.
const MAX_LETTERS: u64 = 20_000;

/// The data of a gzip file, stopped at `limit` bytes whatever the file says about its size.
fn unpack(file: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let broken = || Error::new("This SVG cannot be read");
    let flags = *file.get(3).ok_or_else(broken)?;
    let mut at = 10;
    if flags & 4 != 0 {
        let length = file.get(at..at + 2).ok_or_else(broken)?;
        at += 2 + usize::from(u16::from_le_bytes([length[0], length[1]]));
    }
    // A file name and a comment, each ended by a zero byte.
    for flag in [8, 16] {
        if flags & flag != 0 {
            let rest = file.get(at..).ok_or_else(broken)?;
            at += rest.iter().position(|&b| b == 0).ok_or_else(broken)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    let packed = file.get(at..).ok_or_else(broken)?;
    miniz_oxide::inflate::decompress_to_vec_with_limit(packed, limit).map_err(|e| {
        if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
            Error::new("The picture is too large")
        } else {
            broken()
        }
    })
}

/// The pixels of an embedded picture, as its header states them.
fn stated_pixels(data: &[u8]) -> Option<u64> {
    let (w, h) = if data.starts_with(b"\x89PNG") {
        let reader = png::Decoder::new(Cursor::new(data)).read_info().ok()?;
        (reader.info().width, reader.info().height)
    } else if data.starts_with(b"GIF8") {
        let gif = gif::DecodeOptions::new().read_info(data).ok()?;
        (u32::from(gif.width()), u32::from(gif.height()))
    } else if data.starts_with(b"RIFF") {
        image_webp::WebPDecoder::new(Cursor::new(data))
            .ok()?
            .dimensions()
    } else {
        let jpeg = meta::jpeg(data)?;
        (jpeg.w, jpeg.h)
    };
    Some(u64::from(w) * u64::from(h))
}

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
        unpack(file, unpacked.min(64 << 20) as usize)?
    } else {
        file.to_vec()
    };
    // All embedded pictures together may hold as many pixels as a picture may.
    let embedded = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&embedded);
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            // An SVG inside an SVG would be read with settings of its own, past the limits here.
            // `usvg` also guesses from the content, so both the type and the content must fit.
            resolve_data: Box::new(move |mime, data, options| {
                let kind = matches!(
                    mime,
                    "image/png" | "image/jpeg" | "image/jpg" | "image/gif" | "image/webp"
                );
                let content = data.starts_with(b"\x89PNG")
                    || data.starts_with(&[0xff, 0xd8])
                    || data.starts_with(b"GIF8")
                    || (data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"));
                if !(kind && content) {
                    return None;
                }
                let pixels = stated_pixels(&data)?;
                let before = counted.fetch_add(pixels, Ordering::Relaxed);
                if before.saturating_add(pixels) > max_pixels {
                    return None;
                }
                usvg::ImageHrefResolver::default_data_resolver()(mime, data, options)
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
    if embedded.load(Ordering::Relaxed) > max_pixels {
        return Err(Error::new("The picture is too large"));
    }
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
    fn embedded_svg_is_not_loaded_under_another_name() {
        let inner = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#f00"/></svg>"##;
        let mut packed = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0];
        packed.extend(miniz_oxide::deflate::compress_to_vec(inner, 6));
        packed.extend([0; 8]);
        let shown = |mime: &str, data: &[u8]| {
            let data: String = data.iter().map(|b| format!("%{b:02X}")).collect();
            let body =
                format!(r#"<image href="data:{mime},{data}" x="20" y="20" width="4" height="4"/>"#);
            picture(&body).unwrap() != picture("").unwrap()
        };
        assert!(!shown("text/plain", &packed));
        assert!(!shown("image/png", &packed));
    }

    /// Whether an embedded picture changes what is drawn.
    fn embeds(mime: &str, data: &[u8]) -> Result<bool, Error> {
        let data: String = data.iter().map(|b| format!("%{b:02X}")).collect();
        let body =
            format!(r#"<image href="data:{mime},{data}" x="20" y="20" width="4" height="4"/>"#);
        Ok(picture(&body)? != picture("")?)
    }

    fn red_png(side: u32) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, side, side);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        let pixels = [255, 0, 0].repeat((side * side) as usize);
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    #[test]
    fn embedded_pictures_are_drawn() {
        assert!(embeds("image/png", &red_png(4)).unwrap(), "png");

        let mut gif = Vec::new();
        let mut encoder = gif::Encoder::new(&mut gif, 4, 4, &[255, 0, 0]).unwrap();
        let frame = gif::Frame {
            width: 4,
            height: 4,
            buffer: vec![0; 16].into(),
            ..Default::default()
        };
        encoder.write_frame(&frame).unwrap();
        drop(encoder);
        assert!(embeds("image/gif", &gif).unwrap(), "gif");

        let mut webp = Vec::new();
        image_webp::WebPEncoder::new(&mut webp)
            .encode(&[255, 0, 0].repeat(16), 4, 4, image_webp::ColorType::Rgb8)
            .unwrap();
        assert!(embeds("image/webp", &webp).unwrap(), "webp");

        // A grey JPEG of 8 by 8 pixels, the smallest tables that decode.
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        jpeg.extend([1; 64]);
        jpeg.extend([0xff, 0xc0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        // One code of one bit in each table: "no difference" and "end of block".
        for class in [0x00, 0x10] {
            jpeg.extend([0xff, 0xc4, 0, 20, class, 1]);
            jpeg.extend([0; 15]);
            jpeg.push(0);
        }
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0x3f, 0xff, 0xd9]);
        for mime in ["image/jpeg", "image/jpg"] {
            assert!(embeds(mime, &jpeg).unwrap(), "{mime}");
        }
    }

    #[test]
    fn embedded_pictures_stay_within_the_pixel_budget() {
        // The page allows 100,000 pixels: one picture of 90,000 fits, two do not.
        let one = red_png(300);
        assert!(embeds("image/png", &one).unwrap());
        let data: String = one.iter().map(|b| format!("%{b:02X}")).collect();
        let image = format!(r#"<image href="data:image/png,{data}" width="4" height="4"/>"#);
        let error = picture(&image.repeat(2)).expect_err("refused");
        assert_eq!(error.0, "The picture is too large");
    }

    #[test]
    fn svgz_stops_at_its_limit_whatever_it_claims() {
        let svg = page("").into_bytes();
        let mut file = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0];
        file.extend(miniz_oxide::deflate::compress_to_vec(&svg, 6));
        // The stated size says one byte.
        file.extend([0, 0, 0, 0, 1, 0, 0, 0]);
        assert!(draw(&file, 1, 100_000, 1 << 20).is_ok());
        let error = draw(&file, 1, 100_000, 50).expect_err("refused");
        assert_eq!(error.0, "The picture is too large");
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
