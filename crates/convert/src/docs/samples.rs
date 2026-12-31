//! The formats that no writer of ours makes, proven with small samples: made here, made by the
//! tools Windows has, or taken from the test data named in testdata/NOTICE.txt.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use super::{pack, sheet};
use crate::testing::Bench;

/// The CSV of a workbook.
fn csv(name: &str, bytes: &[u8]) -> String {
    let bench = Bench::new(&[(name, bytes)]);
    let out = bench
        .run("csv", None)
        .unwrap_or_else(|e| panic!("{name}: {}", e.0));
    fs::read_to_string(&out[0]).expect("csv")
}

#[test]
fn old_and_binary_excel_books_are_read() {
    for (name, bytes) in [
        ("d.xls", &include_bytes!("../../testdata/date.xls")[..]),
        ("d.xlsb", &include_bytes!("../../testdata/date.xlsb")[..]),
    ] {
        let text = csv(name, bytes);
        assert!(text.contains("2021-01-01"), "{name}: {text}");
    }
}

#[test]
fn macro_books_give_their_cells_only() {
    let book = sheet::read_csv(b"name,n\nx,2\n", Some(','), "").expect("sheet");
    let bytes = sheet::to_xlsx(&[book]).expect("xlsx");
    assert!(csv("m.xlsm", &bytes).contains("x,2"));
}

#[test]
fn a_presentation_gives_its_text_in_order() {
    let slide = |text: &str| {
        format!(
            "<p:sld xmlns:p=\"p\" xmlns:a=\"a\"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
        )
    };
    let deck = pack::pack(&[
        (
            "ppt/presentation.xml",
            b"<p:presentation xmlns:p=\"p\" xmlns:r=\"r\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"b\"/><p:sldId id=\"257\" r:id=\"a\"/></p:sldIdLst></p:presentation>",
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            b"<Relationships><Relationship Id=\"a\" Target=\"slides/slide1.xml\"/><Relationship Id=\"b\" Target=\"slides/slide2.xml\"/></Relationships>",
        ),
        ("ppt/slides/slide1.xml", slide("second").as_bytes()),
        ("ppt/slides/slide2.xml", slide("first").as_bytes()),
    ])
    .expect("pptx");
    let bench = Bench::new(&[("a.pptx", &deck)]);
    let out = bench.run("txt", None).expect("txt");
    let text = fs::read_to_string(&out[0]).expect("txt");
    let (first, second) = (text.find("first"), text.find("second"));
    assert!(first.is_some() && first < second, "{text}");
}

/// Extracts `bytes` and returns the content of `file` in it.
fn extracted(name: &str, bytes: &[u8], file: &str) -> Vec<u8> {
    let bench = Bench::new(&[(name, bytes)]);
    let out = bench
        .run("extract", None)
        .unwrap_or_else(|e| panic!("{name}: {}", e.0));
    fs::read(out[0].join(file)).unwrap_or_else(|_| panic!("{file} is not in {name}"))
}

#[test]
fn rar_archives_of_both_generations_are_extracted() {
    let old = include_bytes!("../../testdata/noeof.rar");
    assert_eq!(
        extracted("a.rar", old, "test.txt"),
        b"test text document\r\n"
    );
    let stored = include_bytes!("../../testdata/rar5_stored.rar");
    assert_eq!(
        extracted("b.rar", stored, "helloworld.txt"),
        b"hello libarchive test suite!\n"
    );
    let packed = include_bytes!("../../testdata/rar5_compressed.rar");
    assert_eq!(extracted("c.rar", packed, "test.bin").len(), 1200);
}

fn system32(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("Windows"))
        .join("System32")
        .join(program)
}

#[test]
fn disc_images_and_cabinets_are_extracted() {
    let dir = tempfile::tempdir().expect("folder");
    let content = "inside ".repeat(500);
    fs::write(dir.path().join("a.txt"), &content).expect("sample");
    let made = |program: PathBuf, args: &[&str], name: &str| {
        let status = Command::new(&program)
            .args(args)
            .current_dir(dir.path())
            .status()
            .expect("the program that makes the sample");
        assert!(status.success(), "{program:?}");
        fs::read(dir.path().join(name)).expect(name)
    };
    let tar = if cfg!(windows) {
        system32("tar.exe")
    } else {
        PathBuf::from("/usr/bin/bsdtar")
    };
    let iso = made(
        tar,
        &["--format=iso9660", "-cf", "x.iso", "a.txt"],
        "x.iso",
    );
    let mut samples = vec![("x.iso", iso)];
    // Only Windows has a program that makes a cabinet.
    if cfg!(windows) {
        let program = system32("makecab.exe");
        samples.push(("x.cab", made(program, &["a.txt", "x.cab"], "x.cab")));
    }
    for (name, bytes) in samples {
        assert_eq!(
            extracted(name, &bytes, "a.txt"),
            content.as_bytes(),
            "{name}"
        );
    }
}

#[test]
fn bzip2_files_and_tarballs_are_read() {
    let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(Vec::new(), Default::default()));
    let mut header = tar::Header::new_ustar();
    header.set_size(3);
    header.set_mode(0o644);
    tar.append_data(&mut header, "a.txt", &b"one"[..])
        .expect("tar");
    let packed = tar.into_inner().and_then(|z| z.finish()).expect("bz2");
    assert_eq!(extracted("x.tar.bz2", &packed, "a.txt"), b"one");

    let mut one = bzip2::write::BzEncoder::new(Vec::new(), Default::default());
    std::io::Write::write_all(&mut one, b"plain").expect("bz2");
    let one = one.finish().expect("bz2");
    assert_eq!(extracted("n.txt.bz2", &one, "n.txt"), b"plain");

    let bench = Bench::new(&[("bad.bz2", b"BZh9junk")]);
    assert!(bench.run("extract", None).is_err());
}

#[test]
fn pictures_make_a_comic_book_and_back() {
    let bench = Bench::new(&[("2.png", b"\x89PNG two"), ("1.jpg", b"\xff\xd8\xff one")]);
    let out = bench.run("cbz", None).expect("cbz");
    assert_eq!(out.len(), 1);
    let bytes = fs::read(&out[0]).expect("cbz");
    assert_eq!(extracted("c.cbz", &bytes, "2.png"), b"\x89PNG two");
    let again = Bench::new(&[("c.cbz", &bytes)]);
    again.run("zip", None).expect("zip");
}

#[test]
fn a_mobi_book_converts() {
    let book = super::mobi::tests::sample();
    for name in ["a.mobi", "a.azw3"] {
        let bench = Bench::new(&[(name, &book)]);
        let out = bench.run("epub", None).expect(name);
        let again = Bench::new(&[("b.epub", &fs::read(&out[0]).expect("epub"))]);
        let out = again.run("txt", None).expect("txt");
        assert!(
            fs::read_to_string(&out[0])
                .expect("txt")
                .contains("Hello hello")
        );
    }
}
