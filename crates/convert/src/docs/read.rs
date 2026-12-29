//! Readers for DOCX, ODT, RTF, EML, EPUB, FB2, PPTX and ODP.

use std::collections::HashMap;

use super::doc::{Block, Builder, Picture, Span, plain, safe_link};
use super::pack::Pack;
use super::xml::{Elem, Node};
use super::{base64, markup, text, xml};

const DAMAGED: &str = "the file is damaged";

/// The most that all copies of pictures put into one document may take.
const PICTURE_BYTES: usize = 256 << 20;
const TOO_MANY_PICTURES: &str = "the document holds too many pictures";

fn find<'a>(e: &'a Elem, local: &str) -> Option<&'a Elem> {
    e.elems().find_map(|c| {
        if c.local() == local {
            Some(c)
        } else {
            find(c, local)
        }
    })
}

/// A path inside a package, from the folder of the part that names it.
fn join(folder: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("").replace("%20", " ");
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    if target.starts_with('/') {
        parts.clear();
    }
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |x| x.0)
}

/// Id to (target, outside the package).
fn relations(pack: &mut Pack, part: &str) -> HashMap<String, (String, bool)> {
    let name = part.rsplit('/').next().unwrap_or(part);
    let path = join(folder(part), &format!("_rels/{name}.rels"));
    let Ok(root) = pack.xml(&path) else {
        return HashMap::new();
    };
    root.elems()
        .filter_map(|r| {
            let target = r.attr("Target")?;
            let outside = r.attr("TargetMode") == Some("External");
            let target = if outside {
                target.to_string()
            } else {
                join(folder(part), target)
            };
            Some((r.attr("Id")?.to_string(), (target, outside)))
        })
        .collect()
}

struct Docx {
    pack: Pack,
    rels: HashMap<String, (String, bool)>,
    /// List id to whether its first level is numbered.
    numbered: HashMap<String, bool>,
    /// Style id to heading level.
    headings: HashMap<String, u8>,
    b: Builder,
}

/// `<w:b/>` turns a style on; `<w:b w:val="0"/>` turns it off.
fn on(props: Option<&Elem>, name: &str) -> bool {
    props
        .and_then(|p| p.child(name))
        .is_some_and(|e| !matches!(e.attr("val"), Some("0" | "false" | "none")))
}

impl Docx {
    fn run(&mut self, run: &Elem, link: Option<&str>) {
        let props = run.child("rPr");
        let style = Span {
            bold: on(props, "b"),
            italic: on(props, "i"),
            link: link.map(str::to_string),
            ..Span::default()
        };
        for e in run.elems() {
            match e.local() {
                "t" => self.b.push(&e.text(), &style),
                "tab" => self.b.push("\t", &style),
                "br" if e.attr("type") == Some("page") => {
                    self.b.para();
                    self.b.blocks.push(Block::PageBreak);
                }
                "br" | "cr" => self.b.push("\n", &style),
                "drawing" | "pict" | "object" => self.picture(e),
                _ => {}
            }
        }
    }

    fn picture(&mut self, e: &Elem) {
        let id = find(e, "blip")
            .and_then(|b| b.attr("embed"))
            .or_else(|| find(e, "imagedata").and_then(|i| i.attr("id")));
        let alt = find(e, "docPr").and_then(|d| d.attr("descr")).unwrap_or("");
        // A linked (outside) picture is never fetched.
        if let Some((target, false)) = id.and_then(|i| self.rels.get(i))
            && let Ok(bytes) = self.pack.read(&target.clone())
        {
            self.b.blocks.push(Block::Picture(Picture {
                bytes,
                alt: alt.to_string(),
            }));
        }
    }

    fn inline(&mut self, e: &Elem, link: Option<&str>) {
        for child in e.elems() {
            match child.local() {
                "r" => self.run(child, link),
                "hyperlink" => {
                    let url = match child.attr("id").and_then(|i| self.rels.get(i)) {
                        Some((target, true)) => safe_link(target),
                        _ => None,
                    };
                    self.inline(child, url.as_deref());
                }
                // Deleted text and the old form of moved text are not part of the document.
                "del" | "moveFrom" | "pPr" => {}
                _ => self.inline(child, link),
            }
        }
    }

    fn paragraph(&mut self, p: &Elem) {
        let props = p.child("pPr");
        let style = props
            .and_then(|p| p.child("pStyle"))
            .and_then(|s| s.attr("val"));
        let heading = style.and_then(|s| self.headings.get(s).copied());
        let list = props.and_then(|p| p.child("numPr")).and_then(|n| {
            let level = n.child("ilvl").and_then(|l| l.attr("val"));
            let id = n.child("numId")?.attr("val")?;
            (id != "0").then(|| {
                let level: u8 = level.and_then(|l| l.parse().ok()).unwrap_or(0);
                (
                    level.min(8),
                    self.numbered.get(id).copied().unwrap_or(false),
                )
            })
        });
        self.inline(p, None);
        match (heading, list) {
            (Some(level), _) => self.b.end(|s| Block::Heading(level, s)),
            (None, Some((level, ordered))) => self.b.end(|spans| Block::Item {
                level,
                ordered,
                spans,
            }),
            (None, None) => self.b.para(),
        }
    }

    fn body(&mut self, e: &Elem) {
        for child in e.elems() {
            match child.local() {
                "p" => self.paragraph(child),
                "tbl" => {
                    let mut rows = Vec::new();
                    for tr in child.elems().filter(|e| e.local() == "tr") {
                        let mut row = Vec::new();
                        for tc in tr.elems().filter(|e| e.local() == "tc") {
                            // A cell keeps its text; lists and tables inside it become lines.
                            let before = self.b.blocks.len();
                            self.body(tc);
                            let mut cell = Vec::new();
                            for block in self.b.blocks.split_off(before) {
                                if !cell.is_empty() {
                                    cell.extend(plain("\n"));
                                }
                                cell.extend(spans_of(block));
                            }
                            row.push(cell);
                        }
                        rows.push(row);
                    }
                    self.b.blocks.push(Block::Table(rows));
                }
                _ => self.body(child),
            }
        }
    }
}

fn spans_of(block: Block) -> Vec<Span> {
    match block {
        Block::Heading(_, s) | Block::Para(s) | Block::Item { spans: s, .. } => s,
        Block::Table(rows) => rows.into_iter().flatten().flatten().collect(),
        Block::Picture(p) => plain(p.alt),
        Block::PageBreak => Vec::new(),
    }
}

/// Only the document part is read, so macros of a DOCM never come along.
pub fn docx(bytes: Vec<u8>) -> Result<Vec<Block>, String> {
    let mut pack = Pack::open(bytes)?;
    let part = "word/document.xml";
    let root = pack.xml(part)?;
    let rels = relations(&mut pack, part);
    let mut headings = HashMap::new();
    if let Ok(styles) = pack.xml("word/styles.xml") {
        for style in styles.elems() {
            let Some(id) = style.attr("styleId") else {
                continue;
            };
            let name = style
                .child("name")
                .and_then(|n| n.attr("val"))
                .unwrap_or("")
                .to_ascii_lowercase();
            let level = if name == "title" {
                Some(1)
            } else {
                name.strip_prefix("heading ").and_then(|n| n.parse().ok())
            };
            if let Some(level) = level {
                headings.insert(id.to_string(), u8::min(level, 6));
            }
        }
    }
    let mut numbered = HashMap::new();
    if let Ok(numbering) = pack.xml("word/numbering.xml") {
        let mut kinds = HashMap::new();
        for e in numbering.elems().filter(|e| e.local() == "abstractNum") {
            let format = find(e, "numFmt").and_then(|f| f.attr("val"));
            kinds.insert(e.attr("abstractNumId"), format != Some("bullet"));
        }
        for e in numbering.elems().filter(|e| e.local() == "num") {
            let of = e.child("abstractNumId").and_then(|a| a.attr("val"));
            if let (Some(id), Some(&kind)) = (e.attr("numId"), kinds.get(&of)) {
                numbered.insert(id.to_string(), kind);
            }
        }
    }
    let mut docx = Docx {
        pack,
        rels,
        numbered,
        headings,
        b: Builder::default(),
    };
    docx.body(root.child("body").ok_or(DAMAGED)?);
    Ok(docx.b.blocks)
}

/// ODT and ODP share their text markup.
struct Odf {
    pack: Pack,
    /// Style name to (bold, italic, page break before).
    styles: HashMap<String, (bool, bool, bool)>,
    /// List style name to whether it is numbered.
    numbered: HashMap<String, bool>,
    b: Builder,
}

impl Odf {
    fn inline(&mut self, e: &Elem, style: &Span) {
        for node in &e.children {
            let child = match node {
                Node::Text(t) => {
                    self.b.push(&t.replace(['\r', '\n'], " "), style);
                    continue;
                }
                Node::Elem(c) => c,
            };
            let mut style = style.clone();
            match child.local() {
                "s" => {
                    let n = child.attr("c").and_then(|c| c.parse().ok()).unwrap_or(1);
                    self.b.push(&" ".repeat(usize::min(n, 1000)), &style);
                }
                "tab" => self.b.push("\t", &style),
                "line-break" => self.b.push("\n", &style),
                "frame" => self.blocks(child, 0, false),
                "note" | "annotation" => {}
                _ => {
                    if let Some(&(bold, italic, _)) =
                        child.attr("style-name").and_then(|s| self.styles.get(s))
                    {
                        style.bold |= bold;
                        style.italic |= italic;
                    }
                    if child.local() == "a" {
                        style.link = child.attr("href").and_then(safe_link);
                    }
                    self.inline(child, &style);
                }
            }
        }
    }

    fn blocks(&mut self, e: &Elem, level: u8, ordered: bool) {
        for child in e.elems() {
            let styled = child.attr("style-name").and_then(|s| self.styles.get(s));
            if styled.is_some_and(|s| s.2) {
                self.b.blocks.push(Block::PageBreak);
            }
            match child.local() {
                "p" | "h" => {
                    let base = Span {
                        bold: styled.is_some_and(|s| s.0),
                        italic: styled.is_some_and(|s| s.1),
                        ..Span::default()
                    };
                    let heading = (child.local() == "h").then(|| {
                        let level = child.attr("outline-level").and_then(|l| l.parse().ok());
                        level.unwrap_or(1u8).clamp(1, 6)
                    });
                    let plain_base = if heading.is_some() {
                        Span::default()
                    } else {
                        base
                    };
                    self.inline(child, &plain_base);
                    match heading {
                        Some(h) => self.b.end(|s| Block::Heading(h, s)),
                        None if level > 0 => self.b.end(|spans| Block::Item {
                            level: level - 1,
                            ordered,
                            spans,
                        }),
                        None => self.b.para(),
                    }
                }
                "list" => {
                    let ordered = child
                        .attr("style-name")
                        .and_then(|s| self.numbered.get(s).copied())
                        .unwrap_or(ordered);
                    self.blocks(child, level.saturating_add(1).min(9), ordered);
                }
                "table" => {
                    let mut rows = Vec::new();
                    self.rows(child, &mut rows);
                    if !rows.is_empty() {
                        self.b.blocks.push(Block::Table(rows));
                    }
                }
                "image" => {
                    // An address outside the package is never fetched.
                    let part = child.attr("href").map(|h| join("", h));
                    if let Some(bytes) = part.and_then(|p| self.pack.read(&p).ok()) {
                        self.b.blocks.push(Block::Picture(Picture {
                            bytes,
                            alt: String::new(),
                        }));
                    }
                }
                "tracked-changes" | "notes" => {}
                _ => self.blocks(child, level, ordered),
            }
        }
    }

    fn rows(&mut self, table: &Elem, rows: &mut Vec<Vec<Vec<Span>>>) {
        for e in table.elems() {
            if e.local() != "table-row" {
                self.rows(e, rows);
                continue;
            }
            let mut row = Vec::new();
            for cell in e.elems().filter(|c| c.local() == "table-cell") {
                let before = self.b.blocks.len();
                self.blocks(cell, 0, false);
                let mut spans = Vec::new();
                for block in self.b.blocks.split_off(before) {
                    if !spans.is_empty() {
                        spans.extend(plain("\n"));
                    }
                    spans.extend(spans_of(block));
                }
                row.push(spans);
            }
            rows.push(row);
        }
    }
}

fn odf_styles(e: &Elem, odf: &mut Odf) {
    for child in e.elems() {
        let Some(name) = child.attr("name") else {
            odf_styles(child, odf);
            continue;
        };
        match child.local() {
            "style" => {
                let text = child.child("text-properties");
                let paragraph = child.child("paragraph-properties");
                let flags = (
                    text.and_then(|t| t.attr("font-weight")) == Some("bold"),
                    text.and_then(|t| t.attr("font-style")) == Some("italic"),
                    paragraph.and_then(|p| p.attr("break-before")) == Some("page"),
                );
                odf.styles.insert(name.to_string(), flags);
            }
            "list-style" => {
                let numbered = child
                    .elems()
                    .next()
                    .is_some_and(|l| l.local() == "list-level-style-number");
                odf.numbered.insert(name.to_string(), numbered);
            }
            _ => odf_styles(child, odf),
        }
    }
}

/// ODT, or ODP with a page break between slides.
pub fn odf(bytes: Vec<u8>) -> Result<Vec<Block>, String> {
    let mut pack = Pack::open(bytes)?;
    let root = pack.xml("content.xml")?;
    let shared = pack.xml("styles.xml").ok();
    let mut odf = Odf {
        pack,
        styles: HashMap::new(),
        numbered: HashMap::new(),
        b: Builder::default(),
    };
    if let Some(shared) = shared {
        odf_styles(&shared, &mut odf);
    }
    odf_styles(&root, &mut odf);
    let body = root.child("body").ok_or(DAMAGED)?;
    if let Some(slides) = body.child("presentation") {
        for (i, page) in slides.elems().filter(|e| e.local() == "page").enumerate() {
            if i > 0 {
                odf.b.blocks.push(Block::PageBreak);
            }
            odf.blocks(page, 0, false);
        }
    } else {
        odf.blocks(body, 0, false);
    }
    Ok(odf.b.blocks)
}

pub fn pptx(bytes: Vec<u8>) -> Result<Vec<Block>, String> {
    let mut pack = Pack::open(bytes)?;
    let main = "ppt/presentation.xml";
    let root = pack.xml(main)?;
    let rels = relations(&mut pack, main);
    let slides: Vec<String> = root
        .child("sldIdLst")
        .ok_or(DAMAGED)?
        .elems()
        .filter_map(|s| {
            // `id` is the slide's number, `r:id` names its part.
            let id = s.attrs.iter().find(|a| a.0.ends_with(":id"))?;
            rels.get(&id.1).map(|r| r.0.clone())
        })
        .collect();
    let mut b = Builder::default();
    for (i, slide) in slides.iter().enumerate() {
        if i > 0 {
            b.blocks.push(Block::PageBreak);
        }
        let root = pack.xml(slide)?;
        let rels = relations(&mut pack, slide);
        shapes(&root, &mut pack, &rels, &mut b);
    }
    Ok(b.blocks)
}

fn shapes(e: &Elem, pack: &mut Pack, rels: &HashMap<String, (String, bool)>, b: &mut Builder) {
    for child in e.elems() {
        match child.local() {
            "sp" => {
                let title = find(child, "ph")
                    .and_then(|p| p.attr("type"))
                    .is_some_and(|t| t.ends_with("itle"));
                let Some(body) = child.child("txBody") else {
                    continue;
                };
                for p in body.elems().filter(|p| p.local() == "p") {
                    slide_runs(p, b);
                    if title {
                        b.end(|s| Block::Heading(1, s));
                    } else {
                        b.para();
                    }
                }
            }
            "tbl" => {
                let rows = child
                    .elems()
                    .filter(|r| r.local() == "tr")
                    .map(|r| {
                        r.elems()
                            .filter(|c| c.local() == "tc")
                            .map(|c| {
                                c.child("txBody")
                                    .into_iter()
                                    .flat_map(Elem::elems)
                                    .for_each(|p| slide_runs(p, b));
                                b.take().unwrap_or_default()
                            })
                            .collect()
                    })
                    .collect();
                b.blocks.push(Block::Table(rows));
            }
            "pic" => {
                let id = find(child, "blip").and_then(|x| x.attr("embed"));
                if let Some((target, false)) = id.and_then(|i| rels.get(i))
                    && let Ok(bytes) = pack.read(target)
                {
                    let alt = find(child, "cNvPr")
                        .and_then(|p| p.attr("descr"))
                        .unwrap_or("")
                        .to_string();
                    b.blocks.push(Block::Picture(Picture { bytes, alt }));
                }
            }
            _ => shapes(child, pack, rels, b),
        }
    }
}

fn slide_runs(p: &Elem, b: &mut Builder) {
    for r in p.elems() {
        if r.local() == "br" {
            b.push("\n", &Span::default());
        }
        let Some(t) = r.child("t") else { continue };
        let props = r.child("rPr");
        let style = Span {
            bold: props.and_then(|p| p.attr("b")) == Some("1"),
            italic: props.and_then(|p| p.attr("i")) == Some("1"),
            ..Span::default()
        };
        b.push(&t.text(), &style);
    }
}

/// The chapters in reading order, with their pictures put inline.
pub fn epub(bytes: Vec<u8>) -> Result<Vec<Block>, String> {
    let mut pack = Pack::open(bytes)?;
    if pack.names().iter().any(|n| n == "META-INF/rights.xml") {
        return Err("this book is protected against copying".into());
    }
    let container = pack.xml("META-INF/container.xml")?;
    let opf_path = find(&container, "rootfile")
        .and_then(|r| r.attr("full-path"))
        .ok_or(DAMAGED)?
        .to_string();
    let opf = pack.xml(&opf_path)?;
    let items: HashMap<&str, &str> = opf
        .child("manifest")
        .ok_or(DAMAGED)?
        .elems()
        .filter_map(|i| Some((i.attr("id")?, i.attr("href")?)))
        .collect();
    let mut blocks = Vec::new();
    let spine = opf.child("spine").ok_or(DAMAGED)?;
    for (i, item) in spine.elems().enumerate() {
        let Some(href) = item.attr("idref").and_then(|id| items.get(id)) else {
            continue;
        };
        let path = join(folder(&opf_path), href);
        let source = text::decode(&pack.read(&path)?);
        let mut chapter = markup::html(&inline_pictures(&source, &mut pack, folder(&path)))?;
        if i > 0 && !chapter.is_empty() && !blocks.is_empty() {
            blocks.push(Block::PageBreak);
        }
        blocks.append(&mut chapter);
        if blocks.len() > 200_000 {
            return Err("the book is too large".into());
        }
    }
    Ok(blocks)
}

/// Turns `src="picture in the book"` into a data address the HTML reader takes.
fn inline_pictures(source: &str, pack: &mut Pack, base: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find("src=\"") {
        out.push_str(&rest[..at + 5]);
        rest = &rest[at + 5..];
        let Some(end) = rest.find('"') else { break };
        let url = &rest[..end];
        match pack.read(&join(base, url)) {
            Ok(bytes) if !url.contains(':') => {
                out.push_str("data:image/*;base64,");
                out.push_str(&base64::encode(&bytes));
            }
            _ => out.push_str(url),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

pub fn fb2(bytes: &[u8]) -> Result<Vec<Block>, String> {
    fb2_within(bytes, PICTURE_BYTES)
}

/// `room` is the most bytes all copies of the book's pictures may take.
fn fb2_within(bytes: &[u8], room: usize) -> Result<Vec<Block>, String> {
    let root = xml::parse(&text::decode_declared(bytes))?;
    let pictures: HashMap<&str, Vec<u8>> = root
        .elems()
        .filter(|e| e.local() == "binary")
        .filter_map(|e| Some((e.attr("id")?, base64::decode(e.text().as_bytes()))))
        .collect();
    let mut b = Builder::default();
    let mut left = Some(room);
    for body in root.elems().filter(|e| e.local() == "body") {
        fiction(body, 0, &Span::default(), &pictures, &mut left, &mut b);
    }
    left.ok_or(TOO_MANY_PICTURES)?;
    Ok(b.blocks)
}

fn fiction(
    e: &Elem,
    depth: u8,
    style: &Span,
    pictures: &HashMap<&str, Vec<u8>>,
    left: &mut Option<usize>,
    b: &mut Builder,
) {
    for node in &e.children {
        let child = match node {
            Node::Text(t) => {
                // Space between blocks is layout, not text.
                if !t.trim().is_empty() || !b.spans.is_empty() {
                    b.push(&t.replace(['\r', '\n'], " "), style);
                }
                continue;
            }
            Node::Elem(c) => c,
        };
        let mut style = style.clone();
        match child.local() {
            "title" | "subtitle" => {
                fiction(child, depth, &style, pictures, left, b);
                let level = depth.clamp(1, 6);
                let lines = b.blocks.last_mut().filter(|x| matches!(x, Block::Para(_)));
                if let Some(last) = lines {
                    if let Block::Para(s) = last {
                        *last = Block::Heading(level, std::mem::take(s));
                    }
                } else {
                    b.end(|s| Block::Heading(level, s));
                }
            }
            "p" | "v" => {
                fiction(child, depth, &style, pictures, left, b);
                b.para();
            }
            "section" => fiction(child, depth.saturating_add(1), &style, pictures, left, b),
            "image" => {
                let id = child.attr("href").map(|h| h.trim_start_matches('#'));
                if let Some(bytes) = id.and_then(|i| pictures.get(i)) {
                    *left = left.and_then(|n| n.checked_sub(bytes.len()));
                    if left.is_none() {
                        return;
                    }
                    b.blocks.push(Block::Picture(Picture {
                        bytes: bytes.clone(),
                        alt: String::new(),
                    }));
                }
            }
            "emphasis" => {
                style.italic = true;
                fiction(child, depth, &style, pictures, left, b);
            }
            "strong" => {
                style.bold = true;
                fiction(child, depth, &style, pictures, left, b);
            }
            "a" => {
                style.link = child.attr("href").and_then(safe_link);
                fiction(child, depth, &style, pictures, left, b);
            }
            _ => fiction(child, depth, &style, pictures, left, b),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Rtf {
    bold: bool,
    italic: bool,
    /// Inside a group whose text is not part of the document.
    skip: bool,
    uc: usize,
    /// Inside the table of fonts.
    fonts: bool,
    /// The code page of the font in use.
    page: Option<&'static encoding_rs::Encoding>,
}

/// The code page a `\fcharset` number stands for; none for the document's own.
fn charset_page(charset: i32) -> Option<&'static encoding_rs::Encoding> {
    text::codepage(match charset {
        0 => 1252,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

pub fn rtf(bytes: &[u8]) -> Result<Vec<Block>, String> {
    if !bytes.starts_with(b"{\\rtf") {
        return Err(DAMAGED.into());
    }
    let mut b = Builder::default();
    let mut stack = vec![Rtf {
        uc: 1,
        ..Rtf::default()
    }];
    let mut pending: Vec<u8> = Vec::new();
    let mut units: Vec<u16> = Vec::new();
    let mut rows: Vec<Vec<Vec<Span>>> = Vec::new();
    let mut row: Vec<Vec<Span>> = Vec::new();
    let (mut in_table, mut heading, mut item) = (false, None::<u8>, false);
    let (mut at, mut fallback) = (0, 0usize);
    let mut document_page = text::system_page();
    let mut fonts = HashMap::new();
    let (mut font, mut default_font) = (0, 0);
    let mut picture: Option<(usize, Vec<u8>)> = None;
    while at < bytes.len() {
        let c = bytes[at];
        at += 1;
        let state = *stack.last().ok_or(DAMAGED)?;
        let style = Span {
            bold: state.bold,
            italic: state.italic,
            ..Span::default()
        };
        // Bytes and UTF-16 units are collected, then decoded together.
        let hex_escape = c == b'\\' && bytes.get(at) == Some(&b'\'');
        let unicode_escape = c == b'\\'
            && bytes.get(at) == Some(&b'u')
            && bytes
                .get(at + 1)
                .is_some_and(|d| d.is_ascii_digit() || *d == b'-');
        // Plain bytes wait too: the second byte of a two byte letter may be one.
        if !hex_escape && !pending.is_empty() && matches!(c, b'{' | b'}' | b'\\') {
            let page = state.page.unwrap_or(document_page);
            b.push(&page.decode(&pending).0, &style);
            pending.clear();
        }
        if !unicode_escape && !units.is_empty() && fallback == 0 {
            b.push(&String::from_utf16_lossy(&units), &style);
            units.clear();
        }
        match c {
            b'{' => {
                if stack.len() > 200 {
                    return Err(DAMAGED.into());
                }
                stack.push(state);
            }
            b'}' => {
                stack.pop();
                fallback = 0;
                if let Some((depth, hex)) = picture.take_if(|p| p.0 > stack.len()) {
                    let _ = depth;
                    let bytes: Vec<u8> = hex
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .filter_map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
                        .collect();
                    let found = Picture {
                        bytes,
                        alt: String::new(),
                    };
                    if found.kind().is_some() {
                        b.para();
                        b.blocks.push(Block::Picture(found));
                    }
                }
                if stack.is_empty() {
                    break;
                }
            }
            b'\\' => {
                let Some(&next) = bytes.get(at) else { break };
                if !next.is_ascii_alphabetic() {
                    at += 1;
                    match next {
                        b'\'' => {
                            let hex = bytes
                                .get(at..at + 2)
                                .and_then(|h| std::str::from_utf8(h).ok());
                            let byte = hex.and_then(|h| u8::from_str_radix(h, 16).ok());
                            at += 2;
                            if fallback > 0 {
                                fallback -= 1;
                            } else if !state.skip {
                                pending.extend(byte);
                            }
                        }
                        b'*' => stack.last_mut().ok_or(DAMAGED)?.skip = true,
                        b'\\' | b'{' | b'}' if !state.skip => {
                            b.push(&char::from(next).to_string(), &style);
                        }
                        b'~' if !state.skip => b.push("\u{a0}", &style),
                        _ => {}
                    }
                    continue;
                }
                let start = at;
                while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                    at += 1;
                }
                let word = &bytes[start..at];
                let digits = at;
                if bytes.get(at) == Some(&b'-') {
                    at += 1;
                }
                while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
                let number: Option<i32> = std::str::from_utf8(&bytes[digits..at])
                    .ok()
                    .and_then(|n| n.parse().ok());
                if bytes.get(at) == Some(&b' ') {
                    at += 1;
                }
                let top = stack.last_mut().ok_or(DAMAGED)?;
                match word {
                    b"ansicpg" => {
                        let named = number.and_then(|n| text::codepage(n.try_into().ok()?));
                        document_page = named.unwrap_or(document_page);
                    }
                    b"deff" => default_font = number.unwrap_or(0),
                    b"fonttbl" => (top.skip, top.fonts) = (true, true),
                    b"f" if top.fonts => font = number.unwrap_or(0),
                    b"fcharset" if top.fonts => {
                        if let Some(page) = number.and_then(charset_page) {
                            fonts.insert(font, page);
                        }
                    }
                    b"f" => top.page = number.and_then(|n| fonts.get(&n).copied()),
                    b"colortbl" | b"stylesheet" | b"info" | b"header" | b"footer" | b"fldinst"
                    | b"pntext" | b"listtable" => top.skip = true,
                    // `\*\shppict` wraps the picture Word wants shown.
                    b"shppict" => top.skip = false,
                    b"pict" => {
                        top.skip = true;
                        picture = Some((stack.len(), Vec::new()));
                    }
                    b"b" => top.bold = number != Some(0),
                    b"i" => top.italic = number != Some(0),
                    b"uc" => top.uc = number.map_or(1, |n| n.clamp(0, 16) as usize),
                    b"plain" => {
                        (top.bold, top.italic) = (false, false);
                        top.page = fonts.get(&default_font).copied();
                    }
                    b"bin" => at = at.saturating_add(number.unwrap_or(0).max(0) as usize),
                    _ if top.skip => {}
                    b"u" => {
                        units.push(number.unwrap_or(63) as u16);
                        fallback = top.uc;
                    }
                    b"pard" => (in_table, heading, item) = (false, None, false),
                    b"outlinelevel" => {
                        heading = Some(number.map_or(0, |n| n.clamp(0, 5) as u8) + 1);
                    }
                    b"ls" | b"ilvl" => item = true,
                    b"intbl" => in_table = true,
                    b"par" | b"sect" => {
                        if in_table {
                            b.push("\n", &style);
                        } else if let Some(level) = heading {
                            b.end(|s| Block::Heading(level, s));
                        } else if item {
                            b.end(|spans| Block::Item {
                                level: 0,
                                ordered: false,
                                spans,
                            });
                        } else {
                            b.para();
                        }
                        if !in_table && !rows.is_empty() {
                            let table = Block::Table(std::mem::take(&mut rows));
                            let at = b.blocks.len().saturating_sub(1);
                            b.blocks.insert(at, table);
                        }
                    }
                    b"cell" => row.push(b.take().unwrap_or_default()),
                    b"row" => {
                        rows.push(std::mem::take(&mut row));
                        in_table = false;
                    }
                    b"line" => b.push("\n", &style),
                    b"tab" => b.push("\t", &style),
                    b"page" => {
                        b.para();
                        b.blocks.push(Block::PageBreak);
                    }
                    b"emdash" => b.push("—", &style),
                    b"endash" => b.push("–", &style),
                    b"bullet" => b.push("•", &style),
                    b"lquote" => b.push("‘", &style),
                    b"rquote" => b.push("’", &style),
                    b"ldblquote" => b.push("“", &style),
                    b"rdblquote" => b.push("”", &style),
                    _ => {}
                }
            }
            b'\r' | b'\n' => {}
            _ => {
                if let Some((_, hex)) = &mut picture {
                    if c.is_ascii_hexdigit() {
                        hex.push(c);
                    }
                } else if fallback > 0 {
                    fallback -= 1;
                } else if !state.skip {
                    pending.push(c);
                }
            }
        }
    }
    if !pending.is_empty() {
        let page = stack.last().and_then(|s| s.page).unwrap_or(document_page);
        b.push(&page.decode(&pending).0, &Span::default());
    }
    b.para();
    if !rows.is_empty() {
        b.blocks.push(Block::Table(rows));
    }
    Ok(b.blocks)
}

/// Header lines and body of one mail part.
fn part(bytes: &[u8]) -> (HashMap<String, String>, &[u8]) {
    let mut headers: HashMap<String, String> = HashMap::new();
    let mut last = String::new();
    let mut at = 0;
    while at < bytes.len() {
        let end = bytes[at..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| at + i + 1);
        let line = text::decode(&bytes[at..end]);
        let line = line.trim_end();
        at = end;
        if line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(value) = headers.get_mut(&last) {
                value.push(' ');
                value.push_str(line.trim_start());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            last = name.to_ascii_lowercase();
            headers.insert(last.clone(), value.trim().to_string());
        }
    }
    (headers, &bytes[at..])
}

/// `key=value` after the `;` of a header value.
fn parameter(value: &str, key: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|p| {
        let (name, v) = p.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case(key)
            .then(|| v.trim().trim_matches('"').to_string())
    })
}

fn quoted_printable(body: &[u8], header: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut at = 0;
    while at < body.len() {
        let c = body[at];
        at += 1;
        if c == b'_' && header {
            out.push(b' ');
        } else if c != b'=' {
            out.push(c);
        } else if body[at..].starts_with(b"\r\n") {
            at += 2;
        } else if body[at..].starts_with(b"\n") {
            at += 1;
        } else {
            let byte = body
                .get(at..at + 2)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            match byte {
                Some(b) => {
                    out.push(b);
                    at += 2;
                }
                None => out.push(b'='),
            }
        }
    }
    out
}

fn charset(bytes: &[u8], name: Option<&str>) -> String {
    match name.and_then(|n| encoding_rs::Encoding::for_label(n.as_bytes())) {
        Some(e) => e.decode(bytes).0.into_owned(),
        None => text::decode(bytes),
    }
}

/// `=?charset?B?...?=` words in a header.
fn header_words(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    let mut decoded_last = false;
    while let Some(start) = rest.find("=?") {
        let mut fields = rest[start + 2..].splitn(3, '?');
        let (Some(set), Some(kind), Some(tail)) = (fields.next(), fields.next(), fields.next())
        else {
            break;
        };
        let Some(end) = tail.find("?=") else { break };
        let before = &rest[..start];
        // Space between two encoded words is not part of the text.
        if !(decoded_last && before.trim().is_empty()) {
            out.push_str(before);
        }
        let bytes = if kind.eq_ignore_ascii_case("b") {
            base64::decode(&tail.as_bytes()[..end])
        } else {
            quoted_printable(&tail.as_bytes()[..end], true)
        };
        out.push_str(&charset(&bytes, Some(set)));
        rest = &tail[end + 2..];
        decoded_last = true;
    }
    out.push_str(rest);
    out
}

#[derive(Default)]
struct Mail {
    html: Option<String>,
    plain: Option<String>,
    /// Content-ID to bytes.
    pictures: HashMap<String, Vec<u8>>,
}

impl Mail {
    fn walk(&mut self, bytes: &[u8], depth: u32) {
        let (headers, body) = part(bytes);
        let kind = headers.get("content-type").cloned().unwrap_or_default();
        let lower = kind.to_ascii_lowercase();
        if lower.starts_with("multipart/") {
            let Some(boundary) = parameter(&kind, "boundary").filter(|_| depth < 20) else {
                return;
            };
            let mark = format!("--{boundary}").into_bytes();
            let mut starts = Vec::new();
            let mut at = 0;
            while let Some(i) = body[at..].windows(mark.len()).position(|w| w == mark) {
                starts.push(at + i);
                at += i + mark.len();
            }
            for pair in starts.windows(2) {
                let inner = &body[pair[0] + mark.len()..pair[1]];
                let skip = inner.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1);
                self.walk(&inner[skip..], depth + 1);
            }
            return;
        }
        let encoding = headers
            .get("content-transfer-encoding")
            .map(|e| e.to_ascii_lowercase());
        let data = match encoding.as_deref() {
            Some("base64") => base64::decode(body),
            Some("quoted-printable") => quoted_printable(body, false),
            _ => body.to_vec(),
        };
        let attached = headers
            .get("content-disposition")
            .is_some_and(|d| d.to_ascii_lowercase().starts_with("attachment"));
        let set = parameter(&kind, "charset");
        if lower.starts_with("image/") {
            if let Some(id) = headers.get("content-id") {
                let id = id.trim_matches(['<', '>']).to_string();
                self.pictures.insert(id, data);
            }
        } else if attached {
        } else if lower.starts_with("text/html") {
            self.html.get_or_insert(charset(&data, set.as_deref()));
        } else if lower.is_empty() || lower.starts_with("text/plain") {
            self.plain.get_or_insert(charset(&data, set.as_deref()));
        }
    }
}

/// Puts each picture where the body names it, at most `room` bytes of copies in all.
fn inline_cids(
    html: &mut String,
    pictures: &HashMap<String, Vec<u8>>,
    mut room: usize,
) -> Result<(), String> {
    for (id, data) in pictures {
        let name = format!("cid:{id}");
        let count = html.matches(&name).count();
        if count == 0 {
            continue;
        }
        let length = data.len().div_ceil(3) * 4;
        room = room
            .checked_sub(count.saturating_mul(length))
            .ok_or(TOO_MANY_PICTURES)?;
        let inline = format!("data:image/*;base64,{}", base64::encode(data));
        *html = html.replace(&name, &inline);
    }
    Ok(())
}

/// The headers a person reads, then the HTML body, or the plain one. Attachments are left out.
pub fn eml(bytes: &[u8]) -> Result<Vec<Block>, String> {
    let (headers, _) = part(bytes);
    if !["from", "to", "subject", "date"]
        .iter()
        .any(|h| headers.contains_key(*h))
    {
        return Err("this is not a mail message".into());
    }
    let mut blocks = Vec::new();
    if let Some(subject) = headers.get("subject") {
        blocks.push(Block::Heading(1, plain(header_words(subject))));
    }
    for (key, label) in [
        ("from", "From"),
        ("to", "To"),
        ("cc", "Cc"),
        ("date", "Date"),
    ] {
        if let Some(value) = headers.get(key) {
            let mut spans = plain(format!("{label}: "));
            spans[0].bold = true;
            spans.extend(plain(header_words(value)));
            blocks.push(Block::Para(spans));
        }
    }
    let mut mail = Mail::default();
    mail.walk(bytes, 0);
    let body = match (mail.html, mail.plain) {
        (Some(mut html), _) => {
            inline_cids(&mut html, &mail.pictures, PICTURE_BYTES)?;
            markup::html(&html)?
        }
        (None, plain) => markup::txt(&plain.unwrap_or_default())?,
    };
    blocks.extend(body);
    Ok(blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::write;

    #[test]
    fn every_copy_of_a_picture_counts() {
        let book = format!(
            "<FictionBook><body><section>{}</section></body><binary id=\"p\">{}</binary></FictionBook>",
            "<image href=\"#p\"/>".repeat(10),
            base64::encode(&[7; 300])
        );
        assert!(fb2_within(book.as_bytes(), 3000).is_ok());
        assert!(fb2_within(book.as_bytes(), 2999).is_err());
        let pictures = HashMap::from([("p".to_string(), vec![7; 300])]);
        let mut html = "cid:p ".repeat(10);
        assert!(inline_cids(&mut html.clone(), &pictures, 3999).is_err());
        assert!(inline_cids(&mut html, &pictures, 4000).is_ok());
    }

    #[test]
    fn rtf_reads_the_code_pages_it_names() {
        for (source, wanted) in [
            (&b"{\\rtf1\\ansi\\ansicpg1251 \\'cf\\'f0}"[..], "Пр"),
            (
                &b"{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0 A;}{\\f1\\fcharset161 B;}{\\f2\\fcharset128 C;}}\\'e9 \\f1 \\'e1 \\f2 \\'82\\'a0\\plain  \\'e9}"[..],
                "é α あ é",
            ),
        ] {
            let text = write::txt(&rtf(source).expect("rtf"));
            assert_eq!(text.trim(), wanted);
        }
    }
}
