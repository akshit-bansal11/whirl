//! Documents, e-books and slides: any reader into the model, any writer out of it.

use std::path::{Path, PathBuf};

use super::doc::Block;
use super::{markup, mobi, read, text, write};
use crate::{Ctx, Error, Job, Kind, LIMITS, Offer};

const DOCUMENTS: &[&str] = &[
    "docx", "docm", "odt", "rtf", "eml", "md", "html", "txt", "epub", "fb2", "mobi", "azw3", "azw",
];
const SLIDES: &[&str] = &["pptx", "odp"];
const WRITTEN: &[&str] = &["docx", "odt", "html", "md", "txt", "epub", "rtf"];

/// What one kind of input can become.
pub fn targets(kind: &str) -> &'static [&'static str] {
    if DOCUMENTS.contains(&kind) {
        WRITTEN
    } else if SLIDES.contains(&kind) {
        &["txt", "md", "html", "pictures"]
    } else {
        &[]
    }
}

pub fn offers(inputs: &[Kind]) -> Vec<Offer> {
    let Some(first) = inputs.first() else {
        return Vec::new();
    };
    targets(first.ext())
        .iter()
        .filter(|id| inputs.iter().all(|k| targets(k.ext()).contains(id)))
        .filter(|id| !inputs.iter().all(|k| k.ext() == **id))
        .map(|&id| match id {
            "docx" => Offer::format(id, "DOCX", "lib:file-type"),
            "odt" => Offer::format(id, "ODT", "lib:file-pen"),
            "html" => Offer::format(id, "HTML", "lib:file-code"),
            "md" => Offer::format(id, "Markdown", "lib:hash"),
            "epub" => Offer::format(id, "EPUB", "lib:book"),
            "rtf" => Offer::format(id, "RTF", "lib:scroll-text"),
            "pictures" => Offer::format(id, "Pictures out", "lib:gallery"),
            _ => Offer::format("txt", "TXT", "lib:align-left"),
        })
        .collect()
}

pub fn load(bytes: Vec<u8>, kind: &str) -> Result<Vec<Block>, String> {
    match kind {
        "docx" | "docm" => read::docx(bytes),
        "odt" | "odp" => read::odf(bytes),
        "pptx" => read::pptx(bytes),
        "epub" => read::epub(bytes),
        "fb2" => read::fb2(&bytes),
        "mobi" | "azw3" | "azw" => mobi::read(&bytes, LIMITS.unpacked),
        "rtf" => read::rtf(&bytes),
        "eml" => read::eml(&bytes),
        "md" => markup::md(&text::decode(&bytes)),
        "html" => markup::html(&text::decode(&bytes)),
        _ => markup::txt(&text::decode(&bytes)),
    }
}

fn store(blocks: &[Block], to: &str, title: &str) -> Result<Vec<u8>, String> {
    write::fits(blocks)?;
    Ok(match to {
        "docx" => write::docx(blocks)?,
        "odt" => write::odt(blocks)?,
        "epub" => write::epub(blocks, title)?,
        "html" => write::html(blocks).into_bytes(),
        "md" => write::md(blocks).into_bytes(),
        "rtf" => write::rtf(blocks).into_bytes(),
        _ => write::txt(blocks).into_bytes(),
    })
}

pub fn convert(job: &Job, ctx: &Ctx, source: &Path, bytes: Vec<u8>) -> Result<Vec<PathBuf>, Error> {
    let kind = Kind::of(source);
    let blocks = match kind.ext() {
        // The one reader that unpacks more than it is given without a package around it.
        "mobi" | "azw3" | "azw" => mobi::read(&bytes, ctx.limits.unpacked),
        ext => load(bytes, ext),
    }
    .map_err(Error)?;
    ctx.progress(0.5);
    if ctx.cancelled() {
        return Err(Error::new("Conversion cancelled"));
    }
    if job.to == "pictures" {
        let mut outputs = Vec::new();
        for block in &blocks {
            let Block::Picture(p) = block else { continue };
            let Some(kind) = p.kind() else { continue };
            let path = ctx.output(source, if kind == "jpeg" { "jpg" } else { kind });
            std::fs::write(&path, &p.bytes)?;
            outputs.push(path);
        }
        if outputs.is_empty() {
            return Err(Error::new("There are no pictures inside"));
        }
        return Ok(outputs);
    }
    let title = source.file_stem().unwrap_or_default().to_string_lossy();
    let out = store(&blocks, job.to, &title).map_err(Error)?;
    // Done only if it opens again.
    load(out.clone(), job.to).map_err(Error)?;
    let path = ctx.output(source, job.to);
    std::fs::write(&path, out)?;
    Ok(vec![path])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::doc::words;
    use crate::testing::Bench;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn sample() -> String {
        format!(
            "# Title Ω\n\nSome **bold**, *slanted* and [a link](https://example.com).\n\n- one\n- two\n\n| a | b |\n| --- | --- |\n| 1 | ü |\n\n![dot](data:image/png;base64,{PNG})\n\nЖ مرحبا नमस्ते 漢字\n"
        )
    }

    fn all_text(blocks: &[Block]) -> String {
        write::txt(blocks)
    }

    #[test]
    fn every_document_format_keeps_the_text_both_ways() {
        let md = sample();
        let wanted = markup::md(&md).expect("markdown");
        assert!(matches!(&wanted[0], Block::Heading(1, s) if words(s) == "Title Ω"));
        for kind in WRITTEN {
            let bytes = store(&wanted, kind, "t").unwrap();
            let back = load(bytes, kind).unwrap_or_else(|e| panic!("{kind}: {e}"));
            let text = all_text(&back);
            for piece in [
                "Title Ω",
                "bold",
                "slanted",
                "a link",
                "two",
                "ü",
                "مرحبا",
                "漢字",
            ] {
                assert!(text.contains(piece), "{kind} lost {piece}: {text}");
            }
            // Markdown escapes and plain text drops pictures by design.
            if !matches!(*kind, "txt") {
                assert!(
                    back.iter().any(|b| matches!(b, Block::Picture(_))),
                    "{kind} lost the picture"
                );
                assert!(
                    back.iter().any(|b| matches!(b, Block::Table(_))),
                    "{kind} lost the table"
                );
            }
        }
    }

    #[test]
    fn a_mail_and_a_book_are_read() {
        let eml = "Subject: =?utf-8?B?Q2Fmw6k=?=\r\nFrom: a@example.com\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<p>Hi =C3=A9</p><img src=3D\"http://example.com/a.png\">\r\n--x--\r\n";
        let text = all_text(&read::eml(eml.as_bytes()).unwrap());
        assert!(text.contains("Café") && text.contains("Hi é"), "{text}");
        let fb2 = "<FictionBook><body><section><title><p>One</p></title><p>Two <emphasis>three</emphasis></p></section></body></FictionBook>";
        let blocks = read::fb2(fb2.as_bytes()).unwrap();
        assert!(matches!(blocks[0], Block::Heading(1, _)));
        assert!(all_text(&blocks).contains("Two three"));
    }

    #[test]
    fn slides_give_text_in_order() {
        let odp = crate::docs::pack::pack(&[(
            "content.xml",
            b"<o:document-content xmlns:o=\"x\"><o:body><o:presentation><d:page><d:frame><d:text-box><t:p>first</t:p></d:text-box></d:frame></d:page><d:page><t:p>second</t:p></d:page></o:presentation></o:body></o:document-content>",
        )])
        .unwrap();
        let bench = Bench::new(&[("a.odp", &odp)]);
        let out = bench.run("txt", None).expect("txt");
        let text = std::fs::read_to_string(&out[0]).unwrap();
        assert!(text.find("first") < text.find("second"), "{text}");
    }

    #[test]
    fn hostile_documents_load_nothing_from_outside() {
        let html =
            "<img src=\"file:///c:/x.png\"><a href=\"file:///c:/x\">l</a><script>no()</script>";
        let out = write::html(&markup::html(html).expect("html"));
        assert!(!out.contains("file:") && !out.contains("no()"), "{out}");
        for name in ["a.docx", "a.odt", "a.pptx", "a.epub", "a.rtf", "a.eml"] {
            let bench = Bench::new(&[(name, b"PK\x03\x04junk")]);
            assert!(bench.run("txt", None).is_err(), "{name}");
        }
    }
}
