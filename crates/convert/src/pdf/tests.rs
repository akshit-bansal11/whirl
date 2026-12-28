//! Every conversion through the public `run`, reopened by a second reader.

use std::path::Path;

use lopdf::{Document, dictionary};

use super::write::{Data, Paper, Picture, pdf};
use crate::picture::img::Img;
use crate::picture::wic;
use crate::testing::Bench;

fn page(w: u32, h: u32) -> Picture {
    Picture {
        w,
        h,
        data: Data::Rgb {
            rgb: [200, 20, 20].repeat((w * h) as usize),
            alpha: None,
        },
        icc: Vec::new(),
        orientation: 1,
    }
}

fn three() -> Vec<u8> {
    pdf(&[page(96, 48), page(48, 96), page(96, 96)], Paper::Fit, 0.0)
}

fn pages(path: &Path) -> usize {
    Document::load(path).expect("PDF").get_pages().len()
}

fn jpg() -> Vec<u8> {
    wic::encode(
        &Img::new(96, 48, [10, 200, 10, 255]),
        &wic::Options {
            format: wic::Format::Jpg,
            quality: 90,
            tiff: 0,
            dpi: 0.0,
            icc: &[],
            metadata: None,
        },
    )
    .expect("sample JPG")
}

#[test]
fn pictures_to_pdf() {
    let jpg = jpg();
    let bench = Bench::new(&[("a.jpg", &jpg), ("b.jpg", &jpg)]);
    let one = bench.run("pdf", Some("one")).expect("one");
    assert_eq!((one.len(), pages(&one[0])), (1, 2));
    let file = std::fs::read(&one[0]).expect("output");
    assert!(
        file.windows(jpg.len()).any(|w| w == jpg),
        "JPG was recompressed"
    );
    let each = bench.run("pdf", Some("separate")).expect("separate");
    assert_eq!(each.len(), 2);
}

#[test]
fn page_tools() {
    let bench = Bench::new(&[("a.pdf", &three())]);
    for (to, option, count) in [
        ("pages", "odd", 2),
        ("pages", "reverse", 3),
        ("pages", "first", 1),
        ("rotate", "right", 3),
        ("sheet", "two", 2),
        ("sheet", "four", 1),
        ("compress", "low", 3),
        ("grey", "look", 3),
        ("clean", "", 3),
    ] {
        let option = (!option.is_empty()).then_some(option);
        let out = bench.run(to, option).expect(to);
        assert_eq!(pages(&out[0]), count, "{to} {option:?}");
    }
    assert_eq!(bench.run("split", None).expect("split").len(), 3);
    let two = Bench::new(&[("a.pdf", &three()), ("b.pdf", &three())]);
    assert_eq!(pages(&two.run("merge", None).expect("merge")[0]), 6);
}

#[test]
fn pages_to_pictures() {
    let bench = Bench::new(&[("a.pdf", &three())]);
    for to in ["png", "jpg", "tiff"] {
        let out = bench.run(to, None).expect(to);
        assert_eq!(out.len(), 3);
        let file = std::fs::read(&out[0]).expect("output");
        let (img, _) = wic::decode(&file, false, 1 << 24).expect(to);
        // 96 pixels are 72 points are 1 inch, drawn at 150 DPI.
        assert_eq!((img.w, img.h), (150, 75), "{to}");
    }
}

#[test]
fn text_out() {
    // One page with the word Hello in a standard font.
    let mut doc = Document::load_mem(&pdf(&[page(96, 96)], Paper::Fit, 0.0)).expect("PDF");
    let id = *doc.get_pages().get(&1).expect("page");
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let content = doc.add_object(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        b"BT /F 12 Tf 10 10 Td (Hello) Tj ET".to_vec(),
    ));
    let dict = doc.get_dictionary_mut(id).expect("page");
    dict.set(
        "Resources",
        dictionary! { "Font" => dictionary! { "F" => font } },
    );
    dict.set("Contents", content);
    let mut file = Vec::new();
    doc.save_to(&mut file).expect("save");

    let bench = Bench::new(&[("a.pdf", &file)]);
    for to in ["txt", "html", "docx"] {
        let out = bench.run(to, None).expect(to);
        let out = std::fs::read(&out[0]).expect("output");
        assert!(out.windows(5).any(|w| w == b"Hello"), "{to}");
    }
}

#[test]
fn broken_and_protected() {
    let bench = Bench::new(&[("a.pdf", b"%PDF-1.7 nothing")]);
    assert!(bench.run("clean", None).is_err());
    let locked =
        String::from_utf8_lossy(&three()).replace("/Root 1 0 R", "/Root 1 0 R /Encrypt 9 0 R");
    let bench = Bench::new(&[("a.pdf", locked.as_bytes())]);
    assert!(bench.run("clean", None).is_err());
}

#[test]
fn compress_is_never_bigger() {
    let file = three();
    let bench = Bench::new(&[("a.pdf", &file)]);
    for option in [None, Some("high"), Some("low")] {
        let out = bench.run("compress", option).expect("compress");
        let small = std::fs::read(&out[0]).expect("output");
        assert!(small.len() <= file.len());
        let name = out[0].to_string_lossy().into_owned();
        assert_eq!(name.contains("already small"), small == file, "{name}");
    }
}

#[test]
fn grey_pages_are_grey_and_paper_stays_white() {
    let bench = Bench::new(&[("a.pdf", &pdf(&[page(48, 48)], Paper::A4, 100.0))]);
    let grey = bench.run("grey", Some("look")).expect("grey");
    let grey = std::fs::read(&grey[0]).expect("output");
    let bench = Bench::new(&[("g.pdf", &grey)]);
    let shot = bench.run("png", None).expect("render");
    let shot = std::fs::read(&shot[0]).expect("output");
    let (img, _) = wic::decode(&shot, false, 1 << 24).expect("PNG");
    for y in 0..img.h {
        for x in 0..img.w {
            let [r, g, b, _] = img.get(x, y);
            assert!(r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2, "{r} {g} {b}");
        }
    }
    assert_eq!(img.get(0, 0), [255; 4]);
    assert!(img.get(img.w / 2, img.h / 2)[0] < 200);
}
