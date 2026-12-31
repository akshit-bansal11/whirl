//! Round trips through the real ImageIO.

use super::*;
use crate::testing::Bench;

/// Left half red, right half blue.
fn sample() -> Img {
    let mut img = Img::new(64, 32, [220, 20, 20, 255]);
    for y in 0..32 {
        for x in 32..64 {
            img.put(x, y, [20, 20, 220, 255]);
        }
    }
    img
}

fn options(format: Format) -> Options<'static> {
    Options {
        format,
        quality: 95,
        tiff: 4,
        dpi: 0.0,
        icc: &[],
        metadata: None,
    }
}

fn through(name: &str, file: &[u8]) -> Img {
    let bench = Bench::new(&[(name, file)]);
    let out = bench.run("png", None).expect(name);
    let out = std::fs::read(&out[0]).expect("output");
    crate::picture::system::decode(&out, false, 1 << 24)
        .expect("PNG")
        .0
}

fn red_then_blue(img: &Img) {
    assert_eq!((img.w, img.h), (64, 32));
    let (left, right) = (img.get(8, 16), img.get(56, 16));
    assert!(left[0] > 150 && left[2] < 90, "{left:?}");
    assert!(right[2] > 150 && right[0] < 90, "{right:?}");
}

#[test]
fn heic_comes_in() {
    let file = encode(&sample(), &options(Format::Heic)).expect("HEIC written");
    red_then_blue(&through("a.heic", &file));
}

/// The file is made by libavif's `avifenc`, which CI installs.
#[test]
fn avif_comes_in() {
    let dir = tempfile::tempdir().expect("folder");
    let (png, avif) = (dir.path().join("a.png"), dir.path().join("a.avif"));
    let file = crate::picture::system::encode(&sample(), &options(Format::Png)).expect("PNG");
    std::fs::write(&png, file).expect("write");
    let made = std::process::Command::new("avifenc")
        .args([&png, &avif])
        .status()
        .expect("avifenc");
    assert!(made.success());
    red_then_blue(&through("a.avif", &std::fs::read(avif).expect("AVIF")));
}

#[test]
fn tiff_jpg_and_bmp_go_out_and_come_back() {
    for format in [Format::Tiff, Format::Jpg, Format::Bmp] {
        let file = encode(&sample(), &options(format)).expect("written");
        red_then_blue(&decode(&file, false, 1 << 24).expect("read").0);
    }
}

#[test]
fn every_page_of_a_tiff_is_read() {
    let pages_of = [
        image(&sample(), &[]).expect("1"),
        image(&sample(), &[]).expect("2"),
    ];
    let file = write(&pages_of, None, "public.tiff").expect("TIFF");
    assert_eq!(pages(&file, 1 << 24).expect("pages").len(), 2);
    let bench = Bench::new(&[("a.tiff", &file)]);
    assert_eq!(bench.run("png", None).expect("png").len(), 2);
}

#[test]
fn a_picture_that_is_too_large_is_refused_before_decoding() {
    let file = encode(&sample(), &options(Format::Tiff)).expect("TIFF");
    let Err(error) = decode(&file, false, 64 * 32 - 1) else {
        panic!("not refused");
    };
    assert!(error.0.contains("too large"), "{}", error.0);
}

#[test]
fn a_pdf_is_not_a_picture() {
    assert!(decode(b"%PDF-1.4\n%%EOF\n", false, 1 << 24).is_err());
}

#[test]
fn jpeg_xr_is_not_read() {
    // SAFETY: a copy of the list of type names, owned here.
    let list = Cf::owned(unsafe { CGImageSourceCopyTypeIdentifiers() }).expect("types");
    let names = cf::strings(&list);
    assert!(names.iter().any(|n| n == "public.heic"), "{names:?}");
    let found = names.iter().find(|n| {
        ["jpeg-xr", "jpegxr", "jxr", "wmphoto", "ms-photo"]
            .iter()
            .any(|x| n.contains(x))
    });
    assert_eq!(found, None, "{names:?}");
}
