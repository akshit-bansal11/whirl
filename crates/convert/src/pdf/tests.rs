//! Every conversion through the public `run`, reopened by a second reader.

use std::path::Path;

use lopdf::{Document, dictionary};

use super::write::{Data, Paper, Picture, pdf};
use crate::picture::img::Img;
use crate::picture::system;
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
    system::encode(
        &Img::new(96, 48, [10, 200, 10, 255]),
        &system::Options {
            format: system::Format::Jpg,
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
        ("rotate", "r90", 3),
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

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pages_to_pictures() {
    let bench = Bench::new(&[("a.pdf", &three())]);
    for to in ["png", "jpg", "tiff"] {
        let out = bench.run(to, None).expect(to);
        assert_eq!(out.len(), 3);
        let file = std::fs::read(&out[0]).expect("output");
        let (img, _) = system::decode(&file, false, 1 << 24).expect(to);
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

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn grey_pages_are_grey_and_paper_stays_white() {
    let bench = Bench::new(&[("a.pdf", &pdf(&[page(48, 48)], Paper::A4, 100.0))]);
    let grey = bench.run("grey", Some("look")).expect("grey");
    let grey = std::fs::read(&grey[0]).expect("output");
    let bench = Bench::new(&[("g.pdf", &grey)]);
    let shot = bench.run("png", None).expect("render");
    let shot = std::fs::read(&shot[0]).expect("output");
    let (img, _) = system::decode(&shot, false, 1 << 24).expect("PNG");
    for y in 0..img.h {
        for x in 0..img.w {
            let [r, g, b, _] = img.get(x, y);
            assert!(r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2, "{r} {g} {b}");
        }
    }
    assert_eq!(img.get(0, 0), [255; 4]);
    assert!(img.get(img.w / 2, img.h / 2)[0] < 200);
}

/// Every byte a PDF holds, with its streams unpacked.
fn everything(path: &Path) -> Vec<u8> {
    let mut doc = Document::load(path).expect("PDF");
    doc.decompress();
    let mut out = std::fs::read(path).expect("file");
    for object in doc.objects.values() {
        out.extend(format!("{object:?}").bytes());
        if let Ok(stream) = object.as_stream() {
            out.extend_from_slice(&stream.content);
        }
    }
    out
}

fn has(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

fn saved(mut doc: Document) -> Vec<u8> {
    let mut file = Vec::new();
    doc.save_to(&mut file).expect("save");
    file
}

fn two_pages() -> (Document, Vec<lopdf::ObjectId>) {
    let doc =
        Document::load_mem(&pdf(&[page(96, 96), page(96, 96)], Paper::Fit, 0.0)).expect("PDF");
    let ids = doc.get_pages().into_values().collect();
    (doc, ids)
}

#[test]
fn a_removed_page_leaves_nothing_behind() {
    let (mut doc, ids) = two_pages();
    let secret = doc.add_object(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        b"BT (REMOVEDMARK) Tj ET".to_vec(),
    ));
    let second = ids[1];
    doc.get_dictionary_mut(second)
        .expect("page")
        .set("Contents", secret);
    let link = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link",
        "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()],
        "Dest" => vec![second.into(), "Fit".into()],
    });
    let widget = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx",
        "V" => lopdf::Object::string_literal("REMOVEDMARK"), "P" => second,
    });
    doc.get_dictionary_mut(second)
        .expect("page")
        .set("Annots", vec![widget.into()]);
    doc.get_dictionary_mut(ids[0])
        .expect("page")
        .set("Annots", vec![link.into()]);
    let tree = doc.add_object(dictionary! { "Type" => "StructTreeRoot", "K" => second });
    let catalog = doc.catalog_mut().expect("catalog");
    catalog.set("StructTreeRoot", tree);
    catalog.set("AcroForm", dictionary! { "Fields" => vec![widget.into()] });
    let bench = Bench::new(&[("a.pdf", &saved(doc))]);
    let kept = bench.run("pages", Some("first")).expect("first");
    assert!(!has(&everything(&kept[0]), "REMOVEDMARK"));
    let split = bench.run("split", None).expect("split");
    assert!(!has(&everything(&split[0]), "REMOVEDMARK"));
}

#[test]
fn remove_info_reaches_pictures_and_indirect_names() {
    let mut jpg = jpg();
    let tail = jpg.split_off(2);
    jpg.extend(*b"\xff\xfe\0\x0dPICTUREMARK");
    jpg.extend(tail);
    let (mut doc, ids) = two_pages();
    let image = doc.add_object(lopdf::Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Filter" => "DCTDecode" },
        jpg,
    ));
    let launch = doc.add_object(lopdf::Object::Name(b"Launch".to_vec()));
    let action = doc.add_object(dictionary! {
        "S" => launch, "F" => lopdf::Object::string_literal("ACTIONMARK"),
    });
    let file = doc.add_object(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        b"FILEMARK".to_vec(),
    ));
    let spec = dictionary! { "Type" => "Filespec", "EF" => dictionary! { "F" => file } };
    let page = doc.get_dictionary_mut(ids[0]).expect("page");
    page.set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "I" => image } },
    );
    page.set("Thumb", image);
    page.set("A", action);
    page.set("Spec", spec);
    let bench = Bench::new(&[("a.pdf", &saved(doc))]);
    let out = bench.run("clean", None).expect("clean");
    let out = everything(&out[0]);
    for mark in ["PICTUREMARK", "ACTIONMARK", "FILEMARK"] {
        assert!(!has(&out, mark), "{mark}");
    }
}

#[test]
fn compress_leaves_masks_alone() {
    let jpg = jpg();
    let (mut doc, ids) = two_pages();
    let image = |space: &str| {
        lopdf::Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Filter" => "DCTDecode",
                "Width" => 96, "Height" => 48, "BitsPerComponent" => 8, "ColorSpace" => space,
            },
            jpg.clone(),
        )
    };
    let mask = doc.add_object(image("DeviceGray"));
    let mut picture = image("Indexed");
    picture.dict.set("SMask", mask);
    let picture = doc.add_object(picture);
    doc.get_dictionary_mut(ids[0]).expect("page").set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "I" => picture } },
    );
    let mut touched = 0;
    super::edit::compress(&mut doc, &mut |_| {
        touched += 1;
        None
    });
    assert_eq!(touched, 0);
}

#[test]
fn highlights_turn_grey_and_stay_on_sheets() {
    let (mut doc, ids) = two_pages();
    let form = doc.add_object(lopdf::Stream::new(
        dictionary! { "BBox" => vec![0.into(), 0.into(), 10.into(), 10.into()] },
        b"1 0 0 rg 0 0 10 10 re f % FORMMARK".to_vec(),
    ));
    let note = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Square",
        "Rect" => vec![0.into(), 0.into(), 72.into(), 72.into()],
        "AP" => dictionary! { "N" => form },
    });
    doc.get_dictionary_mut(ids[0])
        .expect("page")
        .set("Annots", vec![note.into()]);
    let file = saved(doc);
    for (to, option) in [("grey", "look"), ("sheet", "two")] {
        let bench = Bench::new(&[("a.pdf", &file)]);
        let out = bench.run(to, Some(option)).expect(to);
        assert!(has(&everything(&out[0]), "WhirlA0"), "{to}");
    }
}

#[test]
fn a_page_that_unpacks_without_end_is_refused() {
    let (mut doc, ids) = two_pages();
    let mut bomb = lopdf::Stream::new(lopdf::Dictionary::new(), vec![b' '; 4096]);
    bomb.compress().expect("compress");
    let bomb = doc.add_object(bomb);
    doc.get_dictionary_mut(ids[0])
        .expect("page")
        .set("Contents", bomb);
    assert!(super::edit::content(&doc, ids[0], &mut 100).is_err());
}

#[test]
fn a_jpg_loses_its_private_blocks_on_the_way_into_a_pdf() {
    let plain = jpg();
    // An EXIF block (rotation and a marker) and a comment, right after the start of the picture.
    let exif: &[u8] =
        b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0marker-7f3a";
    let mut file = plain[..2].to_vec();
    for (tag, body) in [(0xe1, exif), (0xfe, b"marker-7f3a".as_slice())] {
        let length = u16::try_from(body.len() + 2).expect("short").to_be_bytes();
        file.extend([0xff, tag, length[0], length[1]]);
        file.extend(body);
    }
    file.extend(&plain[2..]);
    for keep in [false, true] {
        let mut bench = Bench::new(&[("a.jpg", &file)]);
        bench.values.insert("picture.metadata".into(), keep.into());
        let made = bench.run("pdf", None).expect("pdf");
        assert_eq!(pages(&made[0]), 1);
        if !keep {
            assert!(!has(&everything(&made[0]), "marker-7f3a"));
        }
    }
}

/// Two pages with one shared resources dictionary; each draws its own picture, the first
/// through a form.
fn shared_resources() -> Document {
    let (mut doc, ids) = two_pages();
    let image = |mark: &str| {
        lopdf::Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
            },
            mark.as_bytes().to_vec(),
        )
    };
    let first = doc.add_object(image("KEPTMARK"));
    let second = doc.add_object(image("GONEMARK"));
    let resources = doc.new_object_id();
    // The form has the shared dictionary as its own.
    let form = doc.add_object(lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "Resources" => resources,
            "BBox" => vec![0.into(), 0.into(), 9.into(), 9.into()],
        },
        b"/One Do".to_vec(),
    ));
    doc.objects.insert(
        resources,
        dictionary! {
            "XObject" => dictionary! { "Form" => form, "One" => first, "Two" => second },
        }
        .into(),
    );
    for (id, commands) in ids.iter().zip(["/Form Do", "/Two Do"]) {
        let content = doc.add_object(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            commands.as_bytes().to_vec(),
        ));
        let page = doc.get_dictionary_mut(*id).expect("page");
        page.set("Resources", resources);
        page.set("Contents", content);
    }
    doc
}

#[test]
fn shared_resources_keep_only_what_the_kept_page_draws() {
    let bench = Bench::new(&[("a.pdf", &saved(shared_resources()))]);
    for (to, option) in [("pages", Some("first")), ("split", None)] {
        let out = bench.run(to, option).expect(to);
        let out = everything(&out[0]);
        assert!(has(&out, "KEPTMARK"), "{to}");
        assert!(!has(&out, "GONEMARK"), "{to}");
    }
}

#[test]
fn a_page_that_cannot_be_parsed_is_not_cut() {
    let mut doc = shared_resources();
    let first = doc.get_pages()[&1];
    let junk = doc.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), b"(".to_vec()));
    doc.get_dictionary_mut(first)
        .expect("page")
        .set("Contents", junk);
    let bench = Bench::new(&[("a.pdf", &saved(doc))]);
    assert!(bench.run("pages", Some("first")).is_err());
}

#[test]
fn attached_and_hidden_data_of_the_document_goes_with_removed_pages() {
    let (mut doc, ids) = two_pages();
    let data = |mark: &str| lopdf::Stream::new(lopdf::Dictionary::new(), mark.as_bytes().to_vec());
    let attached = doc.add_object(data("AFMARK"));
    let metadata = doc.add_object(data("METAMARK"));
    let page = doc.get_dictionary_mut(ids[0]).expect("page");
    page.set("AF", vec![attached.into()]);
    page.set("Metadata", metadata);
    let catalog = doc.catalog_mut().expect("catalog");
    catalog.set("AF", vec![attached.into()]);
    catalog.set("Metadata", metadata);
    catalog.set("PieceInfo", dictionary! { "A" => metadata });
    catalog.set("Collection", dictionary! { "D" => attached });
    let bench = Bench::new(&[("a.pdf", &saved(doc))]);
    let out = bench.run("pages", Some("first")).expect("first");
    let out = everything(&out[0]);
    assert!(!has(&out, "AFMARK") && !has(&out, "METAMARK"));
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in data.chunks(4) {
        let mut four = [0; 4];
        four[..chunk.len()].copy_from_slice(chunk);
        let mut value = u32::from_be_bytes(four);
        let mut five = [0; 5];
        for digit in five.iter_mut().rev() {
            *digit = b'!' + (value % 85) as u8;
            value /= 85;
        }
        out.extend(&five[..chunk.len() + 1]);
    }
    out.extend(b"~>");
    out
}

/// Runs "Remove info" on a page holding this stream: (output bytes, whether a note was given).
fn removed_info(filter: impl Fn(&mut Document) -> lopdf::Object, data: Vec<u8>) -> (Vec<u8>, bool) {
    let (mut doc, ids) = two_pages();
    let filter = filter(&mut doc);
    let image = doc.add_object(lopdf::Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Filter" => filter },
        data,
    ));
    doc.get_dictionary_mut(ids[0]).expect("page").set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "I" => image } },
    );
    let bench = Bench::new(&[("a.pdf", &saved(doc))]);
    let lines = std::cell::RefCell::new(String::new());
    crate::run(
        "clean",
        None,
        &bench.inputs,
        &bench.out,
        &bench.values,
        &|line| lines.borrow_mut().push_str(&line),
    )
    .expect("clean");
    let out = std::fs::read_dir(&bench.out)
        .expect("folder")
        .flatten()
        .next()
        .expect("output");
    let note = lines.borrow().contains("may still hold info");
    (everything(&out.path()), note)
}

fn marked_jpg() -> Vec<u8> {
    let mut jpg = jpg();
    let tail = jpg.split_off(2);
    jpg.extend(*b"\xff\xfe\0\x0dPICTUREMARK");
    jpg.extend(tail);
    jpg
}

#[test]
fn remove_info_opens_an_ascii85_jpg() {
    let chain =
        |_: &mut Document| lopdf::Object::Array(vec!["ASCII85Decode".into(), "DCTDecode".into()]);
    let (out, note) = removed_info(chain, ascii85(&marked_jpg()));
    assert!(!note && !has(&out, "PICTUREMARK") && !has(&out, "~>"));
}

#[test]
fn remove_info_follows_an_indirect_filter() {
    let filter = |doc: &mut Document| {
        doc.add_object(lopdf::Object::Name(b"DCTDecode".to_vec()))
            .into()
    };
    let (out, note) = removed_info(filter, marked_jpg());
    assert!(!note && !has(&out, "PICTUREMARK"));
}

#[test]
fn remove_info_says_when_a_picture_keeps_its_info() {
    let jpx = |_: &mut Document| lopdf::Object::from("JPXDecode");
    assert!(removed_info(jpx, b"<x:xmpmeta/>".to_vec()).1);
    let dct = |_: &mut Document| lopdf::Object::from("DCTDecode");
    assert!(removed_info(dct, b"not a JPEG".to_vec()).1);
}
