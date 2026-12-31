//! HEIC and AVIF through our own `whirl-media` (the system's FFmpeg is too old to put tiles
//! together, so CI runs these apart). Each sample was made on macOS, by ImageIO or libavif, and the
//! PNG beside it is what macOS makes of it (of the two AVIF grids: the pictures they were made of).

use super::{Format, Img, Options, decode, encode};

const MOST: u64 = 100_000_000;

/// The pixels are those of macOS, but for rounding and the edges between colours, where the two
/// bring the colour planes up to size in their own ways.
fn same(sample: &[u8], reference: &[u8]) -> (Img, Vec<u8>) {
    let (got, icc) = decode(sample, false, MOST).expect("decodes");
    let (want, _) = decode(reference, false, MOST).expect("reference");
    assert_eq!((got.w, got.h), (want.w, want.h));
    let apart: u64 = got
        .px
        .iter()
        .zip(&want.px)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    let mean = apart as f64 / got.px.len() as f64;
    assert!(mean < 2.0, "mean difference {mean}");
    (got, icc)
}

macro_rules! sample {
    ($name:literal) => {
        same(
            include_bytes!(concat!("../testdata/heif/", $name)),
            include_bytes!(concat!("../testdata/heif/", $name, ".png")),
        )
    };
}

#[test]
fn a_heic_comes_in_as_macos_shows_it() {
    sample!("small.heic");
    sample!("plain.avif");
}

#[test]
fn turns_and_mirrors_are_applied() {
    sample!("turned.heic");
    sample!("mirrored.heic");
    sample!("both.heic");
    sample!("turned.avif");
    sample!("mirrored.avif");
}

#[test]
fn the_tiles_of_a_grid_are_put_together() {
    sample!("grid.avif");
    sample!("gridturned.avif");
    let (_, icc) = sample!("tiles.heic");
    assert!(!icc.is_empty(), "the colour profile of a grid is kept");
}

#[test]
fn the_colour_profile_and_the_transparency_are_kept() {
    let (_, icc) = sample!("p3.heic");
    assert_eq!(icc.get(16..20), Some(b"RGB ".as_slice()));
    let (img, _) = sample!("alpha.heic");
    assert!(!img.opaque());
}

#[test]
fn a_picture_over_the_limit_is_refused() {
    let file = include_bytes!("../testdata/heif/small.heic");
    let error = decode(file, false, 200 * 150 - 1)
        .map(|_| ())
        .expect_err("too large");
    assert_eq!(error.0, "The picture is too large");
}

#[test]
fn a_cut_heic_is_refused() {
    let file = include_bytes!("../testdata/heif/small.heic");
    assert!(decode(&file[..file.len() / 2], false, MOST).is_err());
    // Writing is as for any picture.
    let (img, icc) = decode(file, false, MOST).expect("whole");
    let options = Options {
        format: Format::Jpg,
        quality: 90,
        tiff: 1,
        dpi: 72.0,
        icc: &icc,
        metadata: None,
    };
    assert!(encode(&img, &options).is_ok());
}
