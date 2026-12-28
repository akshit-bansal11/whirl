//! Every conversion through the public `run`, reopened by a second reader.

use std::io::Cursor;
use std::path::Path;

use super::img::Img;
use super::{icons, meta, png_of};
use crate::testing::Bench;

fn sample() -> Img {
    let mut img = Img::new(40, 20, [200, 30, 30, 255]);
    for y in 5..15 {
        for x in 10..30 {
            img.put(x, y, [30, 30, 200, 255]);
        }
    }
    img
}

fn png() -> Vec<u8> {
    png_of(&sample(), &[]).expect("sample PNG")
}

/// Width and height as read by a reader that did not write the file.
fn dimensions(path: &Path) -> (u32, u32) {
    let file = std::fs::read(path).expect("output");
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => {
            let reader = png::Decoder::new(Cursor::new(&file[..]))
                .read_info()
                .expect("PNG");
            (reader.info().width, reader.info().height)
        }
        Some("jpg") => {
            let j = meta::jpeg(&file).expect("JPG");
            (j.w, j.h)
        }
        Some("webp") => image_webp::WebPDecoder::new(Cursor::new(&file[..]))
            .expect("WEBP")
            .dimensions(),
        Some("gif") => {
            let reader = gif::DecodeOptions::new().read_info(&file[..]).expect("GIF");
            (reader.width().into(), reader.height().into())
        }
        Some("bmp") => {
            let n = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("BMP"));
            (n(18), n(22))
        }
        _ => {
            let (img, _) = super::wic::decode(&file, true, 1 << 24).expect("picture");
            (img.w, img.h)
        }
    }
}

#[test]
fn every_format() {
    let bench = Bench::new(&[("a.png", &png())]);
    for to in ["jpg", "webp", "gif", "bmp", "tiff"] {
        let out = bench.run(to, None).expect(to);
        assert_eq!(dimensions(&out[0]), (40, 20), "{to}");
    }
    let ico = bench.run("ico", None).expect("ico");
    assert_eq!(dimensions(&ico[0]), (256, 256));
    let icns = bench.run("icns", None).expect("icns");
    let file = std::fs::read(&icns[0]).expect("icns");
    assert!(icons::icns_largest_png(&file).is_some());
}

#[test]
fn every_tool() {
    let bench = Bench::new(&[("a.png", &png())]);
    for (to, option, size) in [
        ("resize", "half", (20, 10)),
        ("resize", "double", (80, 40)),
        ("rotate", "right", (20, 40)),
        ("rotate", "fliph", (40, 20)),
        ("grey", "", (40, 20)),
        ("trim", "", (20, 10)),
        ("clean", "", (40, 20)),
        ("compress", "kb200", (40, 20)),
    ] {
        let option = (!option.is_empty()).then_some(option);
        let out = bench.run(to, option).expect(to);
        assert_eq!(dimensions(&out[0]), size, "{to} {option:?}");
    }
}

#[test]
fn join_and_read_back_each_kind() {
    let bench = Bench::new(&[("a.png", &png()), ("b.png", &png())]);
    for (option, size) in [("down", (40, 40)), ("right", (80, 20)), ("long", (40, 40))] {
        let out = bench.run("join", Some(option)).expect(option);
        assert_eq!(dimensions(&out[0]), size);
    }
    for to in ["jpg", "webp", "gif", "bmp", "tiff", "ico", "icns"] {
        let made = bench.run(to, None).expect(to);
        let file = std::fs::read(&made[0]).expect("output");
        let again = Bench::new(&[(&format!("x.{to}"), &file)]);
        again.run("png", None).expect(to);
    }
}

#[test]
fn metadata_is_removed_without_recompressing() {
    let bench = Bench::new(&[("a.png", &png())]);
    let jpg = std::fs::read(&bench.run("jpg", None).expect("jpg")[0]).expect("jpg");
    let mut tagged = jpg[..2].to_vec();
    tagged.extend(*b"\xff\xfe\0\x08secret");
    tagged.extend_from_slice(&jpg[2..]);
    let bench = Bench::new(&[("a.jpg", &tagged)]);
    let out = bench.run("clean", None).expect("clean");
    let out = std::fs::read(&out[0]).expect("output");
    assert_eq!(out, jpg);
}

#[test]
fn broken_files_are_refused() {
    for name in ["a.png", "a.jpg", "a.gif", "a.icns", "a.svg", "a.webp"] {
        let bench = Bench::new(&[(name, b"not a picture")]);
        assert!(bench.run("bmp", None).is_err(), "{name}");
    }
}

#[test]
#[ignore = "needs whirl-media.exe beside the test program"]
fn rare_formats_through_media() {
    let bench = Bench::new(&[("a.png", &png())]);
    for to in ["tga", "qoi"] {
        bench.run(to, None).expect(to);
    }
}
