//! SVG drawn with `resvg`. Nothing outside the file is read: no linked files, no network.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use resvg::{tiny_skia, usvg};

use super::img::Img;
use super::{icon_png, read_webp, wic};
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

/// An embedded picture, decoded by the converter's own bounded readers and written again as a PNG,
/// with its number of pixels. The renderer never sees the data of the file, so no header can state
/// one size and hold another. Of an animation only the first picture.
fn redrawn(data: &[u8], max_pixels: u64) -> Result<(Vec<u8>, u64), Error> {
    let img = if data.starts_with(b"RIFF") {
        read_webp(data, max_pixels)
            .and_then(|p| p.frames.into_iter().next())
            .ok_or_else(too_many_pixels)?
            .img
    } else {
        wic::decode(data, false, max_pixels)?.0
    };
    let pixels = u64::from(img.w) * u64::from(img.h);
    Ok((icon_png(&img)?, pixels))
}

fn too_many_pixels() -> Error {
    Error::new("The pictures inside this SVG are too large")
}

/// Takes the pixels of every picture from `left`, once for each time it is drawn: patterns, masks
/// and clip paths are drawn again for each shape that asks. False when there are not enough.
fn within(group: &usvg::Group, left: &mut u64) -> bool {
    group.children().iter().all(|node| {
        let fits = match node {
            usvg::Node::Group(inner) => within(inner, left),
            usvg::Node::Image(image) => match image.kind() {
                // Written by `redrawn`, so the width and height are where PNG puts them.
                usvg::ImageKind::PNG(png) => {
                    let side = |at: usize| {
                        u64::from(u32::from_be_bytes([
                            png[at],
                            png[at + 1],
                            png[at + 2],
                            png[at + 3],
                        ]))
                    };
                    let rest = left.checked_sub(side(16) * side(20));
                    *left = rest.unwrap_or(0);
                    rest.is_some()
                }
                _ => true,
            },
            _ => true,
        };
        let mut all = fits;
        node.subroots(|root| all = all && within(root, left));
        all
    })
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
    let spent = Arc::new(AtomicU64::new(0));
    let refused = Arc::new(AtomicBool::new(false));
    let (counted, over) = (Arc::clone(&spent), Arc::clone(&refused));
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            // An SVG inside an SVG would be read with settings of its own, past the limits here.
            // `usvg` also guesses from the content, so both the type and the content must fit.
            resolve_data: Box::new(move |mime, data, _| {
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
                let left = max_pixels.saturating_sub(counted.load(Ordering::Relaxed));
                match redrawn(&data, left) {
                    Ok((png, pixels)) => {
                        counted.fetch_add(pixels, Ordering::Relaxed);
                        Some(usvg::ImageKind::PNG(Arc::new(png)))
                    }
                    Err(error) => {
                        // A damaged picture is left out; one that does not fit is said.
                        if error.0.contains("too large") {
                            over.store(true, Ordering::Relaxed);
                        }
                        None
                    }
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
    let mut left = max_pixels;
    if refused.load(Ordering::Relaxed) || !within(tree.root(), &mut left) {
        return Err(too_many_pixels());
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

    /// A grey JPEG: each block of 8 by 8 pixels is two bits, "no difference" and "end of block".
    fn grey_jpeg(side: u16) -> Vec<u8> {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        jpeg.extend([1; 64]);
        let [high, low] = side.to_be_bytes();
        jpeg.extend([0xff, 0xc0, 0, 11, 8, high, low, high, low, 1, 1, 0x11, 0]);
        // One code of one bit in each table.
        for class in [0x00, 0x10] {
            jpeg.extend([0xff, 0xc4, 0, 20, class, 1]);
            jpeg.extend([0; 15]);
            jpeg.push(0);
        }
        jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
        jpeg.resize(jpeg.len() + usize::from(side / 8).pow(2) / 4, 0);
        jpeg.extend([0xff, 0xd9]);
        jpeg
    }

    fn url(mime: &str, data: &[u8]) -> String {
        let data: String = data.iter().map(|b| format!("%{b:02X}")).collect();
        format!("data:{mime},{data}")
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

        let jpeg = grey_jpeg(16);
        for mime in ["image/jpeg", "image/jpg"] {
            assert!(embeds(mime, &jpeg).unwrap(), "{mime}");
        }
    }

    const REFUSED: &str = "The pictures inside this SVG are too large";

    #[test]
    fn a_header_that_states_a_small_size_hides_nothing() {
        // A screen of one pixel with a first frame of 400 by 400, on a page that allows 100,000.
        let mut gif = Vec::new();
        let mut encoder = gif::Encoder::new(&mut gif, 1, 1, &[255, 0, 0]).unwrap();
        let frame = gif::Frame {
            width: 400,
            height: 400,
            buffer: vec![0; 160_000].into(),
            ..Default::default()
        };
        encoder.write_frame(&frame).unwrap();
        drop(encoder);
        let error = embeds("image/gif", &gif).expect_err("gif");
        assert_eq!(error.0, REFUSED);

        // A size of 1 by 1 behind a marker without a length, before the real one.
        let real = grey_jpeg(400);
        assert_eq!(embeds("image/jpeg", &real).expect_err("jpeg").0, REFUSED);
        let mut jpeg = real[..2].to_vec();
        jpeg.extend([
            0xff, 0xd0, 0xff, 0xc0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0,
        ]);
        jpeg.extend(&real[2..]);
        // Refused for its size, or not a picture at all to Windows: never drawn.
        match embeds("image/jpeg", &jpeg) {
            Ok(drawn) => assert!(!drawn),
            Err(error) => assert_eq!(error.0, REFUSED),
        }
    }

    #[test]
    fn a_picture_counts_each_time_it_is_drawn() {
        // 10,000 pixels, twenty times over, on a page that allows 100,000.
        let data = url("image/png", &red_png(100));
        let image = format!(r#"<image id="i" href="{data}" width="4" height="4"/>"#);
        assert!(picture(&image).is_ok());
        let pattern = format!(
            r#"<pattern id="p" patternUnits="userSpaceOnUse" width="4" height="4">{image}</pattern>"#
        );
        let shape = r#"<rect x="9" y="9" width="8" height="8" fill="url(#p)"/>"#;
        assert!(picture(&format!("{pattern}{shape}")).is_ok());
        let error = picture(&format!("{pattern}{}", shape.repeat(20))).expect_err("pattern");
        assert_eq!(error.0, REFUSED);
        let uses = r##"<use href="#i" x="9"/>"##.repeat(20);
        let error = picture(&format!("<defs>{image}</defs>{uses}")).expect_err("use");
        assert_eq!(error.0, REFUSED);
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
