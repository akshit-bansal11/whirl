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

/// A linear DNG of 64 by 48 grey pixels, written by hand: no camera file is at hand.
fn dng() -> Vec<u8> {
    let (w, h) = (64u32, 48u32);
    let strip = w * h * 6;
    let short = |v: &[u16]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let long = |v: u32| v.to_le_bytes().to_vec();
    let fractions = |v: &[(i32, i32)]| {
        v.iter()
            .flat_map(|&(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat())
            .collect::<Vec<u8>>()
    };
    let identity = [1, 0, 0, 0, 1, 0, 0, 0, 1].map(|v| (v, 1));
    let entries: Vec<(u16, u16, u32, Vec<u8>)> = vec![
        (254, 4, 1, long(0)),
        (256, 4, 1, long(w)),
        (257, 4, 1, long(h)),
        (258, 3, 3, short(&[16, 16, 16])),
        (259, 3, 1, short(&[1])),
        (262, 3, 1, short(&[34892])),
        (273, 4, 1, long(0)), // the strip, filled in below
        (274, 3, 1, short(&[1])),
        (277, 3, 1, short(&[3])),
        (278, 4, 1, long(h)),
        (279, 4, 1, long(strip)),
        (284, 3, 1, short(&[1])),
        (50706, 1, 4, vec![1, 4, 0, 0]),
        (50708, 2, 6, b"Whirl\0".to_vec()),
        (50721, 10, 9, fractions(&identity)),
        (50728, 5, 3, fractions(&[(1, 1); 3])),
        (50778, 3, 1, short(&[21])),
    ];

    let after = 8 + 2 + entries.len() * 12 + 4;
    let extra: usize = entries.iter().map(|e| e.3.len()).filter(|&n| n > 4).sum();
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend((entries.len() as u16).to_le_bytes());
    let mut tail = Vec::new();
    for (tag, kind, count, value) in &entries {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        if *tag == 273 {
            out.extend(((after + extra) as u32).to_le_bytes());
        } else if value.len() > 4 {
            out.extend(((after + tail.len()) as u32).to_le_bytes());
            tail.extend_from_slice(value);
        } else {
            let mut four = value.clone();
            four.resize(4, 0);
            out.extend(four);
        }
    }
    out.extend(0u32.to_le_bytes());
    out.extend(tail);
    out.extend([0, 0x40].repeat((strip / 2) as usize));
    out
}

#[test]
fn a_dng_comes_in() {
    let img = through("a.dng", &dng());
    assert_eq!((img.w, img.h), (64, 48));
}
