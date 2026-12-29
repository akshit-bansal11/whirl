//! Writers from the document model: TXT, Markdown, HTML, EPUB, DOCX, ODT and RTF.

use super::doc::{Block, Picture, Span, words};
use super::{base64, pack, xml};

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

/// Writers fill every row of a table up to the widest one, so that product is bounded.
pub fn fits(blocks: &[Block]) -> Result<(), String> {
    const MAX_CELLS: usize = 4_000_000;
    let big = blocks.iter().any(|block| {
        let Block::Table(rows) = block else {
            return false;
        };
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        rows.len().saturating_mul(width) > MAX_CELLS
    });
    if big {
        return Err("a table is too large".into());
    }
    Ok(())
}

pub fn txt(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading(_, s) | Block::Para(s) => out.push_str(&format!("{}\n\n", words(s))),
            Block::Item { level, spans, .. } => {
                let pad = "  ".repeat(usize::from(*level));
                out.push_str(&format!("{pad}- {}\n", words(spans)));
            }
            Block::Table(rows) => {
                for row in rows {
                    let cells: Vec<String> = row.iter().map(|c| words(c)).collect();
                    out.push_str(&(cells.join("\t") + "\n"));
                }
                out.push('\n');
            }
            Block::Picture(_) => {}
            Block::PageBreak => out.push('\u{c}'),
        }
    }
    out
}

/// The text of a picture: no bracket, no new line, and no mark left to read as one.
fn md_alt(alt: &str) -> String {
    let mut out = String::new();
    for c in alt.chars().filter(|c| !matches!(c, '[' | ']')) {
        if "\\`*_<>|#".contains(c) {
            out.push('\\');
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

fn md_spans(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let mut text = String::new();
        for c in span.text.chars() {
            if "\\`*_[]<>|#".contains(c) {
                text.push('\\');
            }
            text.push(c);
        }
        let core = text.trim();
        if core.is_empty() {
            out.push_str(&text);
            continue;
        }
        let mut styled = core.to_string();
        if span.italic {
            styled = format!("*{styled}*");
        }
        if span.bold {
            styled = format!("**{styled}**");
        }
        if let Some(link) = &span.link {
            styled = format!("[{styled}]({})", link.replace(')', "%29"));
        }
        out.push_str(&text.replacen(core, &styled, 1));
    }
    out.replace('\n', "  \n")
}

pub fn md(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading(level, s) => {
                let marks = "#".repeat(usize::from((*level).clamp(1, 6)));
                out.push_str(&format!("{marks} {}\n\n", md_spans(s)));
            }
            Block::Para(s) => out.push_str(&format!("{}\n\n", md_spans(s))),
            Block::Item {
                level,
                ordered,
                spans,
            } => {
                let pad = "   ".repeat(usize::from(*level));
                let mark = if *ordered { "1." } else { "-" };
                out.push_str(&format!("{pad}{mark} {}\n", md_spans(spans)));
            }
            Block::Table(rows) => {
                out.push('\n');
                let width = rows.iter().map(Vec::len).max().unwrap_or(0);
                for (i, row) in rows.iter().enumerate() {
                    out.push('|');
                    for c in 0..width {
                        let cell = row.get(c).map_or_else(String::new, |s| md_spans(s));
                        out.push_str(&format!(" {} |", cell.replace('\n', " ")));
                    }
                    out.push('\n');
                    if i == 0 {
                        out.push_str(&format!("|{}\n", " --- |".repeat(width)));
                    }
                }
                out.push('\n');
            }
            Block::Picture(p) => {
                if let Some(kind) = p.kind() {
                    let data = base64::encode(&p.bytes);
                    let alt = md_alt(&p.alt);
                    out.push_str(&format!("![{alt}](data:image/{kind};base64,{data})\n\n"));
                }
            }
            Block::PageBreak => out.push_str("---\n\n"),
        }
    }
    out
}

fn html_spans(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let mut text = xml::escape(&span.text).replace('\n', "<br/>");
        if span.italic {
            text = format!("<em>{text}</em>");
        }
        if span.bold {
            text = format!("<strong>{text}</strong>");
        }
        if let Some(link) = &span.link {
            text = format!("<a href=\"{}\">{text}</a>", xml::escape(link));
        }
        out.push_str(&text);
    }
    out
}

/// The body, well formed as XML too. `source` gives the address of each picture.
fn html_body(blocks: &[Block], source: &mut dyn FnMut(&Picture, &str) -> String) -> String {
    let mut out = String::new();
    let mut lists: Vec<&str> = Vec::new();
    for block in blocks {
        let depth = match block {
            Block::Item { level, .. } => usize::from(*level) + 1,
            _ => 0,
        };
        while lists.len() > depth {
            out.push_str(&format!("</li></{}>\n", lists.pop().unwrap_or("ul")));
        }
        match block {
            Block::Heading(level, s) => {
                let n = (*level).clamp(1, 6);
                out.push_str(&format!("<h{n}>{}</h{n}>\n", html_spans(s)));
            }
            Block::Para(s) => out.push_str(&format!("<p>{}</p>\n", html_spans(s))),
            Block::Item { ordered, spans, .. } => {
                let tag = if *ordered { "ol" } else { "ul" };
                if lists.len() == depth {
                    out.push_str("</li>\n<li>");
                } else {
                    while lists.len() < depth {
                        lists.push(tag);
                        out.push_str(&format!("<{tag}><li>"));
                    }
                }
                out.push_str(&html_spans(spans));
            }
            Block::Table(rows) => {
                out.push_str("<table>\n");
                for row in rows {
                    out.push_str("<tr>");
                    for cell in row {
                        out.push_str(&format!("<td>{}</td>", html_spans(cell)));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Block::Picture(p) => {
                if let Some(kind) = p.kind() {
                    let src = source(p, kind);
                    let alt = xml::escape(&p.alt);
                    out.push_str(&format!("<p><img src=\"{src}\" alt=\"{alt}\"/></p>\n"));
                }
            }
            Block::PageBreak => out.push_str("<hr/>\n"),
        }
    }
    while let Some(tag) = lists.pop() {
        out.push_str(&format!("</li></{tag}>\n"));
    }
    out
}

const STYLE: &str = "body{font-family:sans-serif;max-width:46em;margin:auto;padding:1em}table{border-collapse:collapse}td{border:1px solid #999;padding:2px 6px}img{max-width:100%}";

pub fn html(blocks: &[Block]) -> String {
    let body = html_body(blocks, &mut |p, kind| {
        format!("data:image/{kind};base64,{}", base64::encode(&p.bytes))
    });
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"/><style>{STYLE}</style></head><body>\n{body}</body></html>\n"
    )
}

pub fn epub(blocks: &[Block], title: &str) -> Result<Vec<u8>, String> {
    let mut pictures: Vec<(String, &'static str, Vec<u8>)> = Vec::new();
    let body = html_body(blocks, &mut |p, _| {
        let kind = p.kind().unwrap_or("png");
        let name = format!("image{}.{kind}", pictures.len() + 1);
        pictures.push((name.clone(), kind, p.bytes.clone()));
        name
    });
    let title = xml::escape(title);
    let page = format!(
        "{XML}<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>{title}</title><style>{STYLE}</style></head><body>\n{body}</body></html>"
    );
    let nav = format!(
        "{XML}<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>{title}</title></head><body><nav epub:type=\"toc\"><ol><li><a href=\"text.xhtml\">{title}</a></li></ol></nav></body></html>"
    );
    let items: String = pictures
        .iter()
        .enumerate()
        .map(|(i, (name, kind, _))| {
            format!("<item id=\"i{i}\" href=\"{name}\" media-type=\"image/{kind}\"/>")
        })
        .collect();
    // The identifier only has to tell books apart.
    let id = body.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let opf = format!(
        "{XML}<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"id\">urn:whirl:{id:016x}</dc:identifier><dc:title>{title}</dc:title><dc:language>und</dc:language><meta property=\"dcterms:modified\">2000-01-01T00:00:00Z</meta></metadata><manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"text\" href=\"text.xhtml\" media-type=\"application/xhtml+xml\"/>{items}</manifest><spine><itemref idref=\"text\"/></spine></package>"
    );
    let container = format!(
        "{XML}<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>"
    );
    let paths: Vec<String> = pictures.iter().map(|p| format!("OEBPS/{}", p.0)).collect();
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", container.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/nav.xhtml", nav.as_bytes()),
        ("OEBPS/text.xhtml", page.as_bytes()),
    ];
    for (path, (_, _, bytes)) in paths.iter().zip(&pictures) {
        parts.push((path, bytes));
    }
    pack::pack(&parts)
}

/// Picture size in EMU, no wider than the 6.3 inches of an A4 page with margins.
fn emu(p: &Picture) -> (u64, u64) {
    let (w, h) = p.size();
    let (w, h) = (u64::from(w) * 9525, u64::from(h) * 9525);
    let most = 5_760_000;
    if w > most {
        (most, h * most / w)
    } else {
        (w, h)
    }
}

pub fn docx(blocks: &[Block]) -> Result<Vec<u8>, String> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
    let mut rels = vec![
        format!("<Relationship Id=\"rStyles\" Type=\"{R}/styles\" Target=\"styles.xml\"/>"),
        format!("<Relationship Id=\"rNum\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/>"),
    ];
    let mut media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut links = 0usize;
    let mut runs = |spans: &[Span], rels: &mut Vec<String>| {
        let mut out = String::new();
        for span in spans {
            let style = format!(
                "{}{}",
                if span.bold { "<w:b/>" } else { "" },
                if span.italic { "<w:i/>" } else { "" }
            );
            let text =
                xml::escape(&span.text).replace('\n', "</w:t><w:br/><w:t xml:space=\"preserve\">");
            let run = format!(
                "<w:r><w:rPr>{style}</w:rPr><w:t xml:space=\"preserve\">{text}</w:t></w:r>"
            );
            match &span.link {
                Some(url) if !url.starts_with('#') => {
                    links += 1;
                    let id = format!("rLink{links}");
                    rels.push(format!(
                        "<Relationship Id=\"{id}\" Type=\"{R}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                        xml::escape(url)
                    ));
                    out.push_str(&format!("<w:hyperlink r:id=\"{id}\">{run}</w:hyperlink>"));
                }
                _ => out.push_str(&run),
            }
        }
        out
    };
    let mut body = String::new();
    for block in blocks {
        match block {
            Block::Heading(level, s) => {
                let n = (*level).clamp(1, 6);
                body.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"Heading{n}\"/></w:pPr>{}</w:p>",
                    runs(s, &mut rels)
                ));
            }
            Block::Para(s) => body.push_str(&format!("<w:p>{}</w:p>", runs(s, &mut rels))),
            Block::Item {
                level,
                ordered,
                spans,
            } => {
                let num = if *ordered { 2 } else { 1 };
                body.push_str(&format!(
                    "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{num}\"/></w:numPr></w:pPr>{}</w:p>",
                    (*level).min(8),
                    runs(spans, &mut rels)
                ));
            }
            Block::Table(rows) => {
                let width = rows.iter().map(Vec::len).max().unwrap_or(1);
                body.push_str(
                    "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>",
                );
                for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                    body.push_str(&format!("<w:{side} w:val=\"single\" w:sz=\"4\"/>"));
                }
                body.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
                body.push_str(&"<w:gridCol/>".repeat(width));
                body.push_str("</w:tblGrid>");
                for row in rows {
                    body.push_str("<w:tr>");
                    for c in 0..width {
                        let cell = row.get(c).map_or_else(String::new, |s| runs(s, &mut rels));
                        body.push_str(&format!("<w:tc><w:p>{cell}</w:p></w:tc>"));
                    }
                    body.push_str("</w:tr>");
                }
                body.push_str("</w:tbl><w:p/>");
            }
            Block::Picture(p) => {
                let Some(kind) = p.kind() else { continue };
                let n = media.len() + 1;
                let name = format!("image{n}.{kind}");
                rels.push(format!(
                    "<Relationship Id=\"rImg{n}\" Type=\"{R}/image\" Target=\"media/{name}\"/>"
                ));
                media.push((format!("word/media/{name}"), p.bytes.clone()));
                let (cx, cy) = emu(p);
                let alt = xml::escape(&p.alt);
                body.push_str(&format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"{name}\" descr=\"{alt}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rImg{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"));
            }
            Block::PageBreak => body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"),
        }
    }
    let document = format!(
        "{XML}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}</w:body></w:document>"
    );
    let heading: String = (1..=6)
        .map(|n| {
            format!(
                "<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:pPr><w:keepNext/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>",
                n - 1,
                36 - 2 * n
            )
        })
        .collect();
    let styles = format!("{XML}<w:styles xmlns:w=\"{W}\">{heading}</w:styles>");
    let abstracts: String = [("bullet", "\u{2022}"), ("decimal", "%1.")]
        .iter()
        .enumerate()
        .map(|(i, (format, text))| {
            let levels: String = (0..9)
                .map(|l| {
                    let text = text.replace("%1", &format!("%{}", l + 1));
                    format!(
                        "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                        720 * (l + 1)
                    )
                })
                .collect();
            format!("<w:abstractNum w:abstractNumId=\"{i}\">{levels}</w:abstractNum>")
        })
        .collect();
    let numbering = format!(
        "{XML}<w:numbering xmlns:w=\"{W}\">{abstracts}<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>"
    );
    let types = format!(
        "{XML}<Types xmlns=\"{PKG}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/></Types>"
    );
    let root = format!(
        "{XML}<Relationships xmlns=\"{PKG}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
    );
    let rels = format!(
        "{XML}<Relationships xmlns=\"{PKG}/relationships\">{}</Relationships>",
        rels.concat()
    );
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ];
    for (path, bytes) in &media {
        parts.push((path, bytes));
    }
    pack::pack(&parts)
}

fn odt_spans(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let mut text = xml::escape(&span.text)
            .replace('\n', "<text:line-break/>")
            .replace('\t', "<text:tab/>");
        let style = match (span.bold, span.italic) {
            (true, true) => "BI",
            (true, false) => "B",
            (false, true) => "I",
            (false, false) => "",
        };
        if !style.is_empty() {
            text = format!("<text:span text:style-name=\"{style}\">{text}</text:span>");
        }
        if let Some(link) = &span.link {
            text = format!(
                "<text:a xlink:type=\"simple\" xlink:href=\"{}\">{text}</text:a>",
                xml::escape(link)
            );
        }
        out.push_str(&text);
    }
    out
}

pub fn odt(blocks: &[Block]) -> Result<Vec<u8>, String> {
    const MIME: &str = "application/vnd.oasis.opendocument.text";
    let ns =
        |name: &str| format!("xmlns:{name}=\"urn:oasis:names:tc:opendocument:xmlns:{name}:1.0\"");
    let mut media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut body = String::new();
    let mut depth = 0usize;
    for block in blocks {
        let wanted = match block {
            Block::Item { level, .. } => usize::from(*level) + 1,
            _ => 0,
        };
        while depth > wanted {
            body.push_str("</text:list-item></text:list>");
            depth -= 1;
        }
        match block {
            Block::Heading(level, s) => body.push_str(&format!(
                "<text:h text:style-name=\"H{level}\" text:outline-level=\"{level}\">{}</text:h>",
                odt_spans(s)
            )),
            Block::Para(s) => body.push_str(&format!("<text:p>{}</text:p>", odt_spans(s))),
            Block::Item { ordered, spans, .. } => {
                if depth == wanted {
                    body.push_str("</text:list-item><text:list-item>");
                }
                while depth < wanted {
                    let style = if *ordered { "Num" } else { "Bul" };
                    body.push_str(&format!(
                        "<text:list text:style-name=\"{style}\"><text:list-item>"
                    ));
                    depth += 1;
                }
                body.push_str(&format!("<text:p>{}</text:p>", odt_spans(spans)));
            }
            Block::Table(rows) => {
                let width = rows.iter().map(Vec::len).max().unwrap_or(1);
                body.push_str(&format!(
                    "<table:table><table:table-column table:number-columns-repeated=\"{width}\"/>"
                ));
                for row in rows {
                    body.push_str("<table:table-row>");
                    for c in 0..width {
                        let cell = row.get(c).map_or_else(String::new, |s| odt_spans(s));
                        body.push_str(&format!(
                            "<table:table-cell><text:p>{cell}</text:p></table:table-cell>"
                        ));
                    }
                    body.push_str("</table:table-row>");
                }
                body.push_str("</table:table>");
            }
            Block::Picture(p) => {
                let Some(kind) = p.kind() else { continue };
                let name = format!("Pictures/image{}.{kind}", media.len() + 1);
                let (cx, cy) = emu(p);
                let (w, h) = (cx as f64 / 914_400.0, cy as f64 / 914_400.0);
                body.push_str(&format!("<text:p><draw:frame text:anchor-type=\"as-char\" svg:width=\"{w:.3}in\" svg:height=\"{h:.3}in\"><draw:image xlink:href=\"{name}\" xlink:type=\"simple\"/></draw:frame></text:p>"));
                media.push((name, p.bytes.clone()));
            }
            Block::PageBreak => body.push_str("<text:p text:style-name=\"Break\"/>"),
        }
    }
    body.push_str(&"</text:list-item></text:list>".repeat(depth));
    let text_style = |name: &str, props: &str| {
        format!(
            "<style:style style:name=\"{name}\" style:family=\"text\"><style:text-properties {props}/></style:style>"
        )
    };
    let mut styles = text_style("B", "fo:font-weight=\"bold\"")
        + &text_style("I", "fo:font-style=\"italic\"")
        + &text_style("BI", "fo:font-weight=\"bold\" fo:font-style=\"italic\"");
    for n in 1..=6 {
        styles.push_str(&format!("<style:style style:name=\"H{n}\" style:family=\"paragraph\"><style:text-properties fo:font-weight=\"bold\" fo:font-size=\"{}pt\"/></style:style>", 20 - 2 * n.min(5)));
    }
    styles.push_str("<style:style style:name=\"Break\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style><text:list-style style:name=\"Bul\"><text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"\u{2022}\"/></text:list-style><text:list-style style:name=\"Num\"><text:list-level-style-number text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"/></text:list-style>");
    let content = format!(
        "{XML}<office:document-content {} {} {} {} {} xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.2\"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>",
        ns("office"),
        ns("text"),
        ns("table"),
        ns("style"),
        ns("drawing").replace("xmlns:drawing=", "xmlns:draw="),
    );
    let entries: String = media
        .iter()
        .map(|(n, _)| {
            format!("<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"\"/>")
        })
        .collect();
    let manifest = format!(
        "{XML}<manifest:manifest {} manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{MIME}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>{entries}</manifest:manifest>",
        ns("manifest")
    );
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("mimetype", MIME.as_bytes()),
        ("content.xml", content.as_bytes()),
        ("META-INF/manifest.xml", manifest.as_bytes()),
    ];
    for (path, bytes) in &media {
        parts.push((path, bytes));
    }
    pack::pack(&parts)
}

fn rtf_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\line "),
            '\t' => out.push_str("\\tab "),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{}?", *u as i16));
                }
            }
        }
    }
    out
}

fn rtf_spans(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let mut text = format!(
            "{{{}{}{}}}",
            if span.bold { "\\b " } else { "" },
            if span.italic { "\\i " } else { "" },
            rtf_text(&span.text)
        );
        if let Some(link) = &span.link {
            let link = rtf_text(&link.replace('"', "%22"));
            text = format!("{{\\field{{\\*\\fldinst HYPERLINK \"{link}\"}}{{\\fldrslt {text}}}}}");
        }
        out.push_str(&text);
    }
    out
}

pub fn rtf(blocks: &[Block]) -> String {
    let mut out = String::from(
        "{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl{\\f0 Calibri;}}\\paperw11906\\paperh16838\\fs22\n",
    );
    for block in blocks {
        match block {
            Block::Heading(level, s) => out.push_str(&format!(
                "\\pard\\sa120\\outlinelevel{}\\fs{}\\b {}\\b0\\fs22\\par\n",
                level.saturating_sub(1),
                36 - 2 * u32::from((*level).min(6)),
                rtf_spans(s)
            )),
            Block::Para(s) => out.push_str(&format!("\\pard\\sa120 {}\\par\n", rtf_spans(s))),
            Block::Item { level, spans, .. } => out.push_str(&format!(
                "\\pard\\li{}\\fi-240 {{\\pntext\\bullet\\tab}}{}\\par\n",
                360 * (u32::from(*level) + 1),
                rtf_spans(spans)
            )),
            Block::Table(rows) => {
                let width = rows.iter().map(Vec::len).max().unwrap_or(1);
                for row in rows {
                    out.push_str("\\trowd");
                    for c in 1..=width {
                        out.push_str(&format!("\\cellx{}", 9000 * c / width));
                    }
                    out.push_str("\\pard\\intbl ");
                    for c in 0..width {
                        let cell = row.get(c).map_or_else(String::new, |s| rtf_spans(s));
                        out.push_str(&format!("{cell}\\cell "));
                    }
                    out.push_str("\\row\n");
                }
            }
            Block::Picture(p) => {
                let blip = match p.kind() {
                    Some("png") => "\\pngblip",
                    Some("jpeg") => "\\jpegblip",
                    _ => continue,
                };
                let (cx, cy) = emu(p);
                out.push_str(&format!(
                    "\\pard{{\\pict{blip}\\picwgoal{}\\pichgoal{}\n",
                    cx / 635,
                    cy / 635
                ));
                for b in &p.bytes {
                    out.push_str(&format!("{b:02x}"));
                }
                out.push_str("}\\par\n");
            }
            Block::PageBreak => out.push_str("\\page\n"),
        }
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::doc::{plain, safe_link};

    #[test]
    fn a_table_too_wide_for_its_rows_is_refused() {
        let mut rows = vec![vec![plain("a")]; 2001];
        rows[0] = vec![Vec::new(); 2000];
        assert!(fits(&[Block::Table(rows.clone())]).is_err());
        rows.truncate(2000);
        assert!(fits(&[Block::Table(rows)]).is_ok());
    }

    #[test]
    fn no_tag_gets_into_markdown_through_a_link_or_a_picture() {
        for url in [
            "https://a.b/<script>",
            "https://a.b/x y",
            "https://a.b/\n<i>",
        ] {
            assert_eq!(safe_link(url), None, "{url:?}");
        }
        let picture = Block::Picture(Picture {
            bytes: b"GIF89a".to_vec(),
            alt: "a\n\n<script>".into(),
        });
        let out = md(&[picture]);
        assert!(out.starts_with("![a  \\<script\\>]("), "{out}");
    }
}
