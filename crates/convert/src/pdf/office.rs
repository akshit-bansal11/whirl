//! Text and pictures of PDF pages as TXT, HTML and DOCX.

/// What was found on one page.
#[derive(Default)]
pub struct Page {
    pub text: String,
    /// Whole JPEG files with their pixel size.
    pub pictures: Vec<(u32, u32, Vec<u8>)>,
}

pub fn txt(pages: &[Page]) -> String {
    let parts: Vec<&str> = pages.iter().map(|p| p.text.trim_end()).collect();
    parts.join("\n\n") + "\n"
}

/// Text made safe for XML and HTML; characters XML does not allow are dropped.
fn escape(text: &str) -> String {
    text.chars()
        .filter(|&c| c >= ' ' || c == '\t')
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

pub fn html(pages: &[Page]) -> String {
    let body: String = pages
        .iter()
        .map(|p| {
            let lines: String = p
                .text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| format!("<p>{}</p>\n", escape(l)))
                .collect();
            format!("<section>\n{lines}</section>\n")
        })
        .collect();
    format!("<!doctype html>\n<meta charset=\"utf-8\">\n<title>Document</title>\n{body}")
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// A ZIP with stored entries: the pictures are compressed already and the XML is small.
pub fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let at = out.len() as u32;
        // Version 20, no flags, stored, 1 January 1980.
        let mut fields = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        fields.extend(crc32(data).to_le_bytes());
        fields.extend((data.len() as u32).to_le_bytes());
        fields.extend((data.len() as u32).to_le_bytes());
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend([0, 0]);
        out.extend(*b"PK\x03\x04");
        out.extend(&fields);
        out.extend(name.as_bytes());
        out.extend(data);
        central.extend(*b"PK\x01\x02\x14\0");
        central.extend(&fields);
        central.extend([0; 10]);
        central.extend(at.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&central);
    out.extend(*b"PK\x05\x06\0\0\0\0");
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn drawing(n: usize, w: u32, h: u32) -> String {
    // 9525 EMU a pixel, at most 6 inches wide.
    let (mut cx, mut cy) = (u64::from(w) * 9525, u64::from(h) * 9525);
    let widest = 6 * 914_400;
    if cx > widest {
        (cx, cy) = (widest, cy * widest / cx);
    }
    format!(
        "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"p{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
    )
}

pub fn docx(pages: &[Page]) -> Vec<u8> {
    let mut body = String::new();
    let mut rels = String::new();
    let mut media = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
        for line in page.text.lines() {
            body.push_str(&format!(
                "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                escape(line)
            ));
        }
        for (w, h, file) in &page.pictures {
            let n = media.len() + 1;
            body.push_str(&drawing(n, *w, *h));
            rels.push_str(&format!(
                "<Relationship Id=\"p{n}\" Type=\"{R}/image\" Target=\"media/p{n}.jpg\"/>"
            ));
            media.push((format!("word/media/p{n}.jpg"), file.clone()));
        }
    }
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let document = format!(
        "{head}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}</w:body></w:document>"
    );
    let types = format!(
        "{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"
    );
    let root = format!(
        "{head}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"d\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
    );
    let mut entries = vec![
        ("[Content_Types].xml".to_owned(), types.into_bytes()),
        ("_rels/.rels".to_owned(), root.into_bytes()),
        ("word/document.xml".to_owned(), document.into_bytes()),
        (
            "word/_rels/document.xml.rels".to_owned(),
            format!("{head}<Relationships xmlns=\"{RELS}\">{rels}</Relationships>").into_bytes(),
        ),
    ];
    entries.extend(media);
    zip(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        let pages = [Page {
            text: "a < b\u{1}\n".into(),
            pictures: vec![(2000, 1000, vec![1, 2, 3])],
        }];
        assert_eq!(txt(&pages), "a < b\u{1}\n");
        assert!(html(&pages).contains("<p>a &lt; b</p>"));
        let d = docx(&pages);
        assert!(d.starts_with(b"PK\x03\x04"));
        let has = |s: &str| d.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(
            has("a &lt; b") && has("word/media/p1.jpg") && has("cx=\"5486400\" cy=\"2743200\"")
        );
    }
}
