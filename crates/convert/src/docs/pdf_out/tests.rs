//! Every PDF is opened twice: by `lopdf`, which also reads its text back, and by the system's
//! own reader (`Windows.Data.Pdf`, CoreGraphics), which also draws it. Linux has none: there
//! `pdftoppm` draws, and `lopdf` counts the pages.

use std::collections::HashMap;
use std::io::Write;
use std::time::Instant;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object};
#[cfg(windows)]
use windows::Data::Pdf::PdfPageRenderOptions;
#[cfg(windows)]
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

use super::super::sheet::{self, Cell, Sheet};
use super::super::{markup, pack, write};
#[cfg(windows)]
use super::open;
use super::{font, page_count, picture};
use crate::testing::Bench;

/// The PDF of one input, made through the whole converter.
fn pdf(name: &str, bytes: &[u8]) -> Vec<u8> {
    let bench = Bench::new(&[(name, bytes)]);
    let out = bench
        .run("pdf", None)
        .unwrap_or_else(|e| panic!("{name}: {}", e.0));
    std::fs::read(&out[0]).expect("output")
}

fn get<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    match object {
        Object::Reference(id) => doc.get_object(*id).expect("object"),
        other => other,
    }
}

fn entry<'a>(doc: &'a Document, dictionary: &'a Dictionary, key: &str) -> &'a Object {
    get(doc, dictionary.get(key.as_bytes()).expect(key))
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Glyph to text, from a `ToUnicode` map.
fn map(doc: &Document, font: &Object) -> HashMap<u16, String> {
    let font = get(doc, font).as_dict().expect("font");
    let stream = entry(doc, font, "ToUnicode").as_stream().expect("stream");
    let text = String::from_utf8(stream.decompressed_content().expect("inflate")).expect("cmap");
    let mut map = HashMap::new();
    for line in text.lines() {
        let Some((glyph, text)) = line.split_once("> <") else {
            continue;
        };
        let units: Vec<u8> = text
            .trim_end_matches('>')
            .as_bytes()
            .chunks(2)
            .map(|h| u8::from_str_radix(std::str::from_utf8(h).expect("hex"), 16).expect("hex"))
            .collect();
        if let Ok(glyph) = u16::from_str_radix(glyph.trim_start_matches('<'), 16) {
            map.insert(glyph, utf16(&units));
        }
    }
    map
}

struct Read {
    pages: Vec<String>,
    /// Glyphs no font had.
    missing: usize,
}

impl Read {
    fn text(&self) -> String {
        self.pages.concat()
    }
}

/// The text of each page, as a reader that honours `ActualText` copies it, without white space.
fn read(bytes: &[u8]) -> Read {
    let doc = Document::load_mem(bytes).expect("lopdf reads it");
    let mut read = Read {
        pages: Vec::new(),
        missing: 0,
    };
    for (_, id) in doc.get_pages() {
        let page = doc.get_dictionary(id).expect("page");
        let resources = entry(&doc, page, "Resources").as_dict().expect("resources");
        let fonts: HashMap<Vec<u8>, HashMap<u16, String>> = entry(&doc, resources, "Font")
            .as_dict()
            .expect("fonts")
            .iter()
            .map(|(name, font)| (name.clone(), map(&doc, font)))
            .collect();
        let content = Content::decode(&doc.get_page_content(id)).expect("ops");
        let mut out = String::new();
        let mut font = None;
        let mut actual = false;
        for op in content.operations {
            match op.operator.as_str() {
                "BDC" => {
                    let entries = op.operands[1].as_dict().expect("entries");
                    let value = entries.get(b"ActualText").expect("ActualText");
                    out.push_str(&utf16(&value.as_str().expect("string")[2..]));
                    actual = true;
                }
                "EMC" => actual = false,
                "Tf" => font = fonts.get(op.operands[0].as_name().expect("name")),
                "TJ" => {
                    let font = font.expect("a font is set");
                    for item in op.operands[0].as_array().expect("array") {
                        let Ok(glyphs) = item.as_str() else { continue };
                        for g in glyphs.chunks(2) {
                            let glyph = u16::from_be_bytes([g[0], g[1]]);
                            read.missing += usize::from(glyph == 0);
                            if !actual {
                                out.push_str(font.get(&glyph).expect("the glyph has a text"));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        read.pages.push(squeeze(&out));
    }
    let counted = page_count(bytes).expect("the system opens it");
    assert_eq!(counted as usize, read.pages.len());
    read
}

fn squeeze(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The width and height of the first page, in points.
fn page_size(bytes: &[u8]) -> (f32, f32) {
    let doc = Document::load_mem(bytes).expect("reads");
    let id = *doc.get_pages().values().next().expect("a page");
    let page = doc.get_dictionary(id).expect("page");
    let media = entry(&doc, page, "MediaBox").as_array().expect("box");
    let number = |i: usize| media[i].as_float().expect("number");
    (number(2), number(3))
}

/// Page `index` as CoreGraphics draws it, as a PNG.
#[cfg(target_os = "macos")]
fn draw(bytes: &[u8], index: u32) -> Vec<u8> {
    crate::pdf::draw(bytes, index, 108)
}

/// Page `index` as poppler draws it, as a PNG.
#[cfg(all(unix, not(target_os = "macos")))]
fn draw(bytes: &[u8], index: u32) -> Vec<u8> {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::write(folder.path().join("a.pdf"), bytes).expect("written");
    let page = (index + 1).to_string();
    let drawn = std::process::Command::new("pdftoppm")
        .args([
            "-png",
            "-r",
            "108",
            "-singlefile",
            "-f",
            &page,
            "a.pdf",
            "page",
        ])
        .current_dir(folder.path())
        .status()
        .expect("pdftoppm, of poppler-utils");
    assert!(drawn.success());
    std::fs::read(folder.path().join("page.png")).expect("page")
}

/// Page `index` as Windows draws it, as a PNG.
#[cfg(windows)]
fn draw(bytes: &[u8], index: u32) -> Vec<u8> {
    let page = open(bytes).expect("opens").GetPage(index).expect("page");
    let size = page.Size().expect("size");
    let options = PdfPageRenderOptions::new().expect("options");
    options
        .SetDestinationWidth((size.Width * 1.5) as u32)
        .expect("width");
    options
        .SetDestinationHeight((size.Height * 1.5) as u32)
        .expect("height");
    let stream = InMemoryRandomAccessStream::new().expect("stream");
    page.RenderWithOptionsToStreamAsync(&stream, &options)
        .expect("render")
        .join()
        .expect("rendered");
    let length = stream.Size().expect("size") as u32;
    let reader =
        DataReader::CreateDataReader(&stream.GetInputStreamAt(0).expect("input")).expect("reader");
    reader
        .LoadAsync(length)
        .expect("load")
        .join()
        .expect("loaded");
    let mut png = vec![0; length as usize];
    reader.ReadBytes(&mut png).expect("bytes");
    png
}

/// The page is not blank, and it is kept for a person to look at.
fn shot(bytes: &[u8], name: &str) {
    let png = draw(bytes, 0);
    let (_, _, pixels) = picture::decode(&png, 100_000_000)
        .expect("decodes")
        .expect("size");
    let dark = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[1] < 128)
        .count();
    assert!(dark > 50, "{name} is an empty page");
    if let Some(folder) = std::env::var_os("WHIRL_PDF_SHOTS") {
        let folder = std::path::PathBuf::from(folder);
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join(format!("{name}.png")), png).expect("shot");
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let chunk = |out: &mut Vec<u8>, kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(data);
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend(crc.sum().to_be_bytes());
    };
    let mut raw = Vec::new();
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            let alpha = if x < width / 2 { 255 } else { 90 };
            raw.extend([(x % 256) as u8, (y % 256) as u8, 160, alpha]);
        }
    }
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(&raw).expect("packs");
    let mut head = [width.to_be_bytes(), height.to_be_bytes()].concat();
    head.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed.finish().expect("packed"));
    chunk(&mut out, b"IEND", b"");
    out
}

const SAMPLE: &str = "# Report heading\n\nSome **bold**, *slanted* and [a link](https://example.com/page).\n\n- first point\n- second point\n\n1. one\n2. two\n\n| Name | Amount |\n| --- | --- |\n| apples | 12 |\n| pears | 7 |\n";
const PIECES: &[&str] = &[
    "Reportheading",
    "Somebold,slantedandalink.",
    "firstpoint",
    "secondpoint",
    "one",
    "two",
    "Name",
    "apples",
    "pears",
];

#[test]
fn every_document_kind_becomes_a_pdf_with_its_text() {
    let blocks = markup::md(SAMPLE).expect("markdown");
    let docx = write::docx(&blocks).expect("docx");
    let inputs: Vec<(&str, Vec<u8>)> = vec![
        ("a.docx", docx.clone()),
        ("a.docm", docx),
        ("a.odt", write::odt(&blocks).expect("odt")),
        ("a.rtf", write::rtf(&blocks).into_bytes()),
        ("a.epub", write::epub(&blocks, "t").expect("epub")),
        ("a.html", write::html(&blocks).into_bytes()),
        ("a.md", SAMPLE.into()),
    ];
    for (name, bytes) in inputs {
        let out = pdf(name, &bytes);
        let text = read(&out).text();
        for piece in PIECES {
            assert!(text.contains(piece), "{name} lost {piece}: {text}");
        }
        // The ODT writer keeps no numbering, so only the source itself is held to it.
        if name == "a.md" {
            assert!(text.contains("1.one2.two"), "{text}");
        }
    }
    let other = [
        ("a.txt", "plain words here".to_string()),
        (
            "a.eml",
            "Subject: hello\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nplain words here\r\n"
                .to_string(),
        ),
        (
            "a.fb2",
            "<FictionBook><body><section><p>plain words here</p></section></body></FictionBook>"
                .to_string(),
        ),
    ];
    for (name, source) in other {
        let out = pdf(name, source.as_bytes());
        assert!(read(&out).text().contains("plainwordshere"), "{name}");
    }
}

fn odp() -> Vec<u8> {
    pack::pack(&[(
        "content.xml",
        b"<o:document-content xmlns:o=\"x\"><o:body><o:presentation><d:page><d:frame><d:text-box><t:p>first slide</t:p></d:text-box></d:frame></d:page><d:page><t:p>second slide</t:p></d:page></o:presentation></o:body></o:document-content>",
    )])
    .expect("odp")
}

fn pptx() -> Vec<u8> {
    let slide = |text: &str| {
        format!(
            "<p:sld xmlns:p=\"x\" xmlns:a=\"y\"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
        )
    };
    pack::pack(&[
        (
            "ppt/presentation.xml",
            b"<p:presentation xmlns:p=\"x\" xmlns:r=\"z\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/><p:sldId id=\"257\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/></p:presentation>",
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            b"<Relationships><Relationship Id=\"rId1\" Target=\"slides/slide1.xml\"/><Relationship Id=\"rId2\" Target=\"slides/slide2.xml\"/></Relationships>",
        ),
        ("ppt/slides/slide1.xml", slide("first slide").as_bytes()),
        ("ppt/slides/slide2.xml", slide("second slide").as_bytes()),
    ])
    .expect("pptx")
}

#[test]
fn every_slide_is_a_page() {
    for (name, bytes) in [("a.odp", odp()), ("a.pptx", pptx())] {
        let pages = read(&pdf(name, &bytes)).pages;
        assert_eq!(pages, ["firstslide", "secondslide"], "{name}");
    }
    let out = pdf("a.pptx", &pptx());
    let (width, height) = page_size(&out);
    assert!(width > height, "the slide's own shape");
}

fn book() -> Vec<Sheet> {
    let row = |a: &str, b: f64| vec![Cell::Text(a.into()), Cell::Number(b)];
    vec![
        Sheet {
            name: "Fruit".into(),
            rows: std::iter::once(vec![Cell::Text("Name".into()), Cell::Text("Amount".into())])
                .chain((0..120).map(|i| row(&format!("fruit {i}"), f64::from(i) * 1.5)))
                .collect(),
        },
        Sheet {
            name: "Second".into(),
            rows: vec![row("alone", 1.0)],
        },
    ]
}

#[test]
fn sheets_start_pages_under_their_names_and_repeat_the_first_row() {
    let xlsx = sheet::to_xlsx(&book()).expect("xlsx");
    let inputs = [
        ("a.xlsx", xlsx.clone()),
        ("a.xlsm", xlsx),
        ("a.ods", sheet::to_ods(&book()).expect("ods")),
    ];
    for (name, bytes) in inputs {
        let out = pdf(name, &bytes);
        let pages = read(&out).pages;
        assert!(pages.len() >= 3, "{name}: {}", pages.len());
        assert!(pages[0].starts_with("FruitNameAmount"), "{}", pages[0]);
        assert!(pages[1].starts_with("NameAmount"), "{}", pages[1]);
        assert!(pages.last().expect("last").starts_with("Secondalone"));
        assert!(pages.concat().contains("fruit119178.5"));
        if name == "a.xlsx" {
            shot(&out, "sheet");
        }
    }
    for (name, text) in [("a.csv", "a,b\nc,d\n"), ("a.tsv", "a\tb\nc\td\n")] {
        assert!(
            read(&pdf(name, text.as_bytes())).text().ends_with("abcd"),
            "{name}"
        );
    }
}

#[test]
fn a_wide_table_goes_on_over_further_pages() {
    let line = |row: u32| {
        (0..40)
            .map(|c| format!("value-{row}-{c}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let csv = format!("{}\n{}\n", line(0), line(1));
    let out = pdf("a.csv", csv.as_bytes());
    let read = read(&out);
    assert!(read.pages.len() > 1);
    let text = read.text();
    for c in 0..40 {
        assert!(text.contains(&format!("value-1-{c}")), "{c}");
    }
    let (width, height) = page_size(&out);
    assert!(width > height, "on its side");
}

#[test]
fn a_long_cell_breaks_over_pages_under_a_repeated_first_row() {
    let words: String = (0..3000).map(|i| format!("w{i} ")).collect();
    let md = format!("| Head | Other |\n| --- | --- |\n| {words} | end |\n");
    let pages = read(&pdf("a.md", md.as_bytes())).pages;
    assert!(pages.len() > 1);
    assert!(pages.iter().all(|p| p.starts_with("HeadOther")));
    let text = pages.concat();
    assert!(text.contains("w0w1w2") && text.contains("w2999") && text.contains("end"));
}

/// Latin, Cyrillic, Greek, CJK, Arabic, Hebrew, Hindi.
const SCRIPTS: &[(&str, &str)] = &[
    ("latin", "Office waffles fly: façade, naïve, Łódź."),
    ("cyrillic", "Съешь же ещё этих мягких французских булок."),
    ("greek", "Ξεσκεπάζω την ψυχοφθόρα βδελυγμία."),
    ("cjk", "天地玄黄 いろはにほへと 다람쥐 헌 쳇바퀴"),
    ("arabic", "السلام عليكم ورحمة الله. لا إله"),
    ("hebrew", "שלום עולם, זה מבחן (123)."),
    ("hindi", "हिन्दी में क्षत्रिय और कृपया किताब पढ़िए।"),
];

#[test]
fn the_text_of_every_script_is_the_text_of_the_source() {
    for (name, line) in SCRIPTS {
        let source = format!("{line}\n{line} {line} {line} {line}\n");
        let out = pdf("a.txt", source.as_bytes());
        let read = read(&out);
        assert_eq!(read.text(), squeeze(&source), "{name}");
        assert_eq!(read.missing, 0, "{name} has glyphs no font holds");
        shot(&out, name);
    }
}

#[test]
fn emoji_keep_their_text_and_are_seen() {
    let source = "Smile 😀 thumbs 👍🏽 family 👨‍👩‍👧 done\n";
    let out = pdf("a.txt", source.as_bytes());
    assert_eq!(read(&out).text(), squeeze(source));
    shot(&out, "emoji");
}

#[test]
fn very_many_large_emoji_are_quick_and_small() {
    let text = "# \u{1F600} \u{1F680} \u{1F600}\n\n".repeat(1_500);
    let started = Instant::now();
    let out = pdf("a.md", text.as_bytes());
    let took = started.elapsed();
    eprintln!("{} bytes, {took:?}", out.len());
    assert!(took.as_secs() < 60, "{took:?}");
    assert!(out.len() < 3 << 20, "{}", out.len());
}

#[test]
fn a_word_document_has_its_table_picture_link_and_bookmarks() {
    let mut blocks = markup::md(SAMPLE).expect("markdown");
    blocks.push(super::super::doc::Block::Picture(
        super::super::doc::Picture {
            bytes: png(400, 240),
            alt: "shades".into(),
        },
    ));
    let out = pdf("a.docx", &write::docx(&blocks).expect("docx"));
    shot(&out, "word");
    let doc = Document::load_mem(&out).expect("reads");
    assert!(doc.catalog().expect("catalog").has(b"Outlines"));
    let has = |needle: &[u8]| out.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"/URI (https://example.com/page)"));
    assert!(has(b"/SMask"));
    for unwanted in [&b"/Author"[..], b"/Producer", b"/Creator", b"/CreationDate"] {
        assert!(!has(unwanted));
    }
}

#[test]
fn a_picture_larger_than_the_page_is_made_to_fit() {
    let data = super::super::base64::encode(&png(3000, 5000));
    let md = format!("![big](data:image/png;base64,{data})\n");
    let out = pdf("a.md", md.as_bytes());
    let doc = Document::load_mem(&out).expect("reads");
    let id = *doc.get_pages().values().next().expect("a page");
    let content = Content::decode(&doc.get_page_content(id)).expect("ops");
    let cm = content
        .operations
        .iter()
        .find(|o| o.operator == "cm")
        .expect("a picture");
    let number = |i: usize| cm.operands[i].as_float().expect("number");
    assert!(number(0) <= 595.3 - 112.0 && number(3) <= 841.9 - 112.0);
    assert!(number(4) >= 0.0 && number(5) >= 0.0);
    shot(&out, "picture");
}

#[test]
fn a_jpg_loses_its_camera_data_and_keeps_its_pixels() {
    let mut jpg = vec![0xff, 0xd8];
    jpg.extend([0xff, 0xe1, 0, 8]);
    jpg.extend(b"Exif\0\0");
    let rest = [
        0xff, 0xc0, 0, 11, 8, 0, 2, 0, 3, 1, 1, 0x11, 0, 0xff, 0xda, 0, 2, 7, 7, 0xff, 0xd9,
    ];
    jpg.extend(rest);
    let (clean, components) = picture::clean_jpeg(&jpg).expect("a jpg");
    assert_eq!(components, 1);
    assert_eq!(clean, [&[0xff, 0xd8][..], &rest].concat());
    assert!(picture::clean_jpeg(&jpg[..9]).is_none());
}

#[test]
fn a_font_that_forbids_embedding_is_known() {
    let font = |flags: u16| {
        let mut data = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        data.extend(b"OS/2");
        data.extend([0; 4]);
        data.extend(28u32.to_be_bytes());
        data.extend(10u32.to_be_bytes());
        data.extend([0; 8]);
        data.extend(flags.to_be_bytes());
        data
    };
    assert!(font::may_embed(&font(0), 0) && font::may_embed(&font(8), 0));
    assert!(font::may_embed(&font(4), 0));
    for flags in [2, 0x100, 0x200] {
        assert!(!font::may_embed(&font(flags), 0), "{flags}");
    }
}

#[test]
fn three_hundred_pages_are_quick() {
    let text: String = (0..11_000)
        .map(|i| format!("Line {i}: the quick brown fox jumps over the lazy dog.\n"))
        .collect();
    let started = Instant::now();
    let out = pdf("a.txt", text.as_bytes());
    let took = started.elapsed();
    let pages = page_count(&out).expect("opens");
    eprintln!(
        "{pages} pages, {} bytes, {took:?} with the checks",
        out.len()
    );
    assert!(pages >= 300, "{pages}");
    assert!(took.as_secs() < 20, "{took:?}");
}

#[test]
fn broken_and_hostile_files_are_refused_or_harmless() {
    for name in ["a.docx", "a.odt", "a.pptx", "a.epub", "a.xlsx", "a.rtf"] {
        let bench = Bench::new(&[(name, b"PK\x03\x04junk")]);
        assert!(bench.run("pdf", None).is_err(), "{name}");
    }
    let html = format!(
        "<a href=\"file:///c:/x\">local</a><img src=\"file:///c:/x.png\" alt=\"gone\"><script>no()</script><p>{}</p><img src=\"data:image/png;base64,iVBORw0KGgo=\">",
        "x".repeat(60_000)
    );
    let out = pdf("a.html", html.as_bytes());
    assert!(!out.windows(5).any(|w| w == b"file:"));
    assert!(read(&out).text().contains(&"x".repeat(100)));
    // Nothing at all is still a page.
    assert_eq!(read(&pdf("a.txt", b"")).pages.len(), 1);
}

#[test]
fn the_menu_offers_pdf_first_with_its_page_sizes() {
    let menu = crate::menu(&["docx", "xlsx"], 2);
    assert!(menu.contains(r#""items":[{"id":"pdf""#), "{menu}");
    assert!(menu.contains("Clean Letter"), "{menu}");
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn pdf_is_offered_exactly_when_it_can_be_written() {
    let off = super::shape::unavailable();
    let menu = crate::menu(&["docx"], 1);
    assert!(menu.contains(r#""items":[{"id":"pdf""#), "{menu}");
    assert_eq!(menu.contains(r#""off":"#), off.is_some(), "{menu}");
    let bench = Bench::new(&[("a.txt", b"words")]);
    assert_eq!(bench.run("pdf", None).is_ok(), off.is_none());
}
