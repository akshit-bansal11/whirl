//! SVG drawn with `resvg`. Nothing outside the file is read: no linked files, no network.

use resvg::{tiny_skia, usvg};

use super::img::Img;
use crate::Error;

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
            ..Default::default()
        },
        ..Default::default()
    };
    // Reading the fonts of the PC takes a while, so only for a file with letters.
    if data.windows(4).any(|w| w == b"text") {
        options.fontdb_mut().load_system_fonts();
    }
    let tree = usvg::Tree::from_data(&data, &options).map_err(|_| broken())?;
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

    #[test]
    fn draws_letters_of_two_scripts() {
        for word in ["Hello", "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}"] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><text x="5" y="40" font-size="30">{word}</text></svg>"#
            );
            let img = draw(svg.as_bytes(), 1, 100_000, 1 << 20).unwrap();
            let drawn = img.px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
            assert!(drawn > 50, "{word}: {drawn}");
        }
    }
}
