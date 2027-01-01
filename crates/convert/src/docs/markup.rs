//! Readers for plain text, Markdown and HTML. Nothing outside the file is ever loaded: a picture
//! is taken only from a `data:` address.

use super::base64;
use super::doc::{Block, Builder, Picture, Span, safe_link};

const MAX_BLOCKS: usize = 200_000;

/// A result that is cut short must not pass for the whole.
fn whole(blocks: Vec<Block>) -> Result<Vec<Block>, String> {
    if blocks.len() > MAX_BLOCKS {
        return Err("the text has too many lines or blocks".into());
    }
    Ok(blocks)
}

pub fn txt(source: &str) -> Result<Vec<Block>, String> {
    let mut b = Builder::default();
    let text = source.replace("\r\n", "\n");
    for (i, page) in text.split('\u{c}').enumerate() {
        if i > 0 {
            b.blocks.push(Block::PageBreak);
        }
        for line in page.lines() {
            if b.blocks.len() > MAX_BLOCKS {
                return whole(b.blocks);
            }
            b.push(line, &Span::default());
            b.para();
        }
    }
    whole(b.blocks)
}

fn data_picture(src: &str, alt: &str) -> Option<Picture> {
    let (head, data) = src.strip_prefix("data:")?.split_once(',')?;
    let picture = Picture {
        bytes: head
            .ends_with(";base64")
            .then(|| base64::decode(data.as_bytes()))?,
        alt: alt.to_string(),
    };
    picture.kind()?;
    Some(picture)
}

/// `[label](url)` at the start of `rest`: the label, the address, and the bytes used.
fn md_link(rest: &str) -> Option<(&str, &str, usize)> {
    let label_end = rest.find("](")?;
    let label = rest.get(1..label_end)?;
    let url_end = rest[label_end + 2..].find(')')? + label_end + 2;
    Some((label, &rest[label_end + 2..url_end], url_end + 1))
}

/// The text without the backslashes that escape its marks.
fn unbackslash(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => out.extend(chars.next()),
            _ => out.push(c),
        }
    }
    out
}

fn md_inline<'a>(text: &'a str, style: &Span, b: &mut Builder, depth: u32) {
    let mut style = style.clone();
    let mut plain = String::new();
    let mut at = 0;
    // After one search for `](` and `)` has failed, every later one would too.
    let mut no_link = false;
    let mut link_at = |rest: &'a str| {
        let found = (!no_link).then(|| md_link(rest)).flatten();
        // Only a search that found nothing at all counts: `rest` may lack its `[`.
        no_link |= found.is_none();
        found
    };
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if c == '\\'
            && let Some(next) = rest[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            plain.push(next);
            at += 2;
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            plain.push_str(&rest[1..=end]);
            at += end + 2;
            continue;
        }
        if rest.starts_with("![")
            && let Some((alt, url, used)) = link_at(&rest[1..])
        {
            b.push(&std::mem::take(&mut plain), &style);
            let alt = unbackslash(alt);
            match data_picture(url, &alt) {
                Some(picture) => {
                    b.para();
                    b.blocks.push(Block::Picture(picture));
                }
                None => b.push(&alt, &style),
            }
            at += used + 1;
            continue;
        }
        if c == '['
            && depth < 4
            && let Some((label, url, used)) = link_at(rest)
        {
            b.push(&std::mem::take(&mut plain), &style);
            let mut inner = style.clone();
            inner.link = safe_link(url);
            md_inline(label, &inner, b, depth + 1);
            at += used;
            continue;
        }
        // An underscore inside a word is only a letter.
        let inside_word = c == '_'
            && text[..at].ends_with(char::is_alphanumeric)
            && rest[1..].starts_with(char::is_alphanumeric);
        if (c == '*' || c == '_') && !inside_word {
            let double = rest[1..].starts_with(c);
            let mark = &rest[..if double { 2 } else { 1 }];
            let on = if double { style.bold } else { style.italic };
            if on || rest[mark.len()..].contains(mark) {
                b.push(&std::mem::take(&mut plain), &style);
                if double {
                    style.bold = !on;
                } else {
                    style.italic = !on;
                }
                at += mark.len();
                continue;
            }
        }
        plain.push(c);
        at += c.len_utf8();
    }
    b.push(&plain, &style);
}

fn md_item(line: &str) -> Option<(u8, bool, &str)> {
    let body = line.trim_start();
    let level = u8::try_from((line.len() - body.len()) / 2)
        .unwrap_or(8)
        .min(8);
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| body.strip_prefix(m)) {
        return Some((level, false, rest));
    }
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = body[digits..]
        .strip_prefix(". ")
        .or_else(|| body[digits..].strip_prefix(") "))?;
    (digits > 0 && digits < 10).then_some((level, true, rest))
}

fn md_cells(line: &str) -> Vec<String> {
    let line = line.trim().trim_start_matches('|');
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if c == '|' && !escaped {
            cells.push(String::new());
        } else if let Some(cell) = cells.last_mut() {
            cell.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    cells
}

pub fn md(source: &str) -> Result<Vec<Block>, String> {
    let mut b = Builder::default();
    let mut para = String::new();
    let mut lines = source.lines().peekable();
    let flush = |para: &mut String, b: &mut Builder| {
        md_inline(&std::mem::take(para), &Span::default(), b, 0);
        b.para();
    };
    while let Some(line) = lines.next() {
        if b.blocks.len() > MAX_BLOCKS {
            return whole(b.blocks);
        }
        let trimmed = line.trim();
        let hashes = trimmed.len() - trimmed.trim_start_matches('#').len();
        if trimmed.starts_with("```") {
            flush(&mut para, &mut b);
            for code in lines.by_ref() {
                if code.trim().starts_with("```") {
                    break;
                }
                b.blocks.push(Block::Para(super::doc::plain(code)));
            }
        } else if trimmed.is_empty() {
            flush(&mut para, &mut b);
        } else if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            flush(&mut para, &mut b);
            md_inline(trimmed[hashes..].trim(), &Span::default(), &mut b, 0);
            b.end(|s| Block::Heading(hashes as u8, s));
        } else if matches!(trimmed, "---" | "***" | "___") {
            flush(&mut para, &mut b);
            b.blocks.push(Block::PageBreak);
        } else if trimmed.starts_with('|') {
            flush(&mut para, &mut b);
            let mut rows = Vec::new();
            let mut next = Some(line);
            while let Some(row) = next {
                let cells = md_cells(row);
                let rule = cells
                    .iter()
                    .all(|c| c.trim().chars().all(|c| c == '-' || c == ':'));
                if !rule {
                    let cells = cells.iter().map(|cell| {
                        md_inline(cell.trim(), &Span::default(), &mut b, 0);
                        b.take().unwrap_or_default()
                    });
                    rows.push(cells.collect());
                }
                next = lines.next_if(|l| l.trim().starts_with('|'));
            }
            b.blocks.push(Block::Table(rows));
        } else if let Some((level, ordered, rest)) = md_item(line) {
            flush(&mut para, &mut b);
            md_inline(rest, &Span::default(), &mut b, 0);
            b.end(|spans| Block::Item {
                level,
                ordered,
                spans,
            });
        } else {
            if !para.is_empty() {
                let hard = para.ends_with("  ");
                para.truncate(para.trim_end().len());
                para.push(if hard { '\n' } else { ' ' });
            }
            para.push_str(line.trim_start());
        }
    }
    flush(&mut para, &mut b);
    whole(b.blocks)
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "euro" => '€',
        _ => {
            let code = match name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => name.strip_prefix('#')?.parse().ok()?,
            };
            return char::from_u32(code);
        }
    })
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // A name is short, so only the next few bytes are looked at.
        let found = rest
            .bytes()
            .take(12)
            .position(|b| b == b';')
            .filter(|&e| e <= 10)
            .and_then(|e| Some((entity(&rest[1..e])?, e)));
        let (c, used) = found.map_or(('&', 1), |(c, e)| (c, e + 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

/// The value of an attribute inside a tag.
fn attr(tag: &str, wanted: &str) -> Option<String> {
    let mut rest = tag.split_once(char::is_whitespace)?.1.trim_start();
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(rest.len());
        let (name, after) = rest.split_at(end.max(1).min(rest.len()));
        let after = after.trim_start();
        let Some(value) = after.strip_prefix('=') else {
            rest = after;
            continue;
        };
        let value = value.trim_start();
        let (value, next) = match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split_once(q).unwrap_or((&value[1..], "")),
            _ => value.split_once(char::is_whitespace).unwrap_or((value, "")),
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(unescape(value));
        }
        rest = next.trim_start();
    }
    None
}

/// Where the tag that starts `rest` ends. A `>` inside a quoted value does not end it. A quote
/// that is stray, seen by a `<` before it closes, is not minded: the first `>` ends the tag.
fn tag_end(rest: &str) -> Option<usize> {
    let mut quote = None;
    let mut value_next = false;
    for (i, c) in rest.char_indices().skip(1) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) if c == '<' => break,
            Some(_) => {}
            None if value_next && (c == '"' || c == '\'') => quote = Some(c),
            None if c == '>' => return Some(i),
            None => {}
        }
        value_next = c == '=' || (value_next && c.is_ascii_whitespace());
    }
    rest.find('>')
}

#[derive(Default)]
struct Html {
    b: Builder,
    style: Span,
    bold: u32,
    italic: u32,
    lists: Vec<bool>,
    item: bool,
    heading: Option<u8>,
    tables: Vec<Vec<Vec<Vec<Span>>>>,
    pre: u32,
}

impl Html {
    /// Ends the block being written, as the kind the open tags say.
    fn flush(&mut self) {
        // Inside a table everything stays in its cell.
        if !self.tables.is_empty() {
            self.b.push(" ", &Span::default());
        } else if let Some(level) = self.heading {
            self.b.end(|s| Block::Heading(level, s));
        } else if self.item {
            let level = u8::try_from(self.lists.len().saturating_sub(1)).unwrap_or(8);
            let ordered = self.lists.last().copied().unwrap_or(false);
            self.b.end(|spans| Block::Item {
                level: level.min(8),
                ordered,
                spans,
            });
        } else {
            self.b.para();
        }
    }

    fn end_cell(&mut self) {
        let spans = self.b.take().unwrap_or_default();
        if let Some(cell) = self
            .tables
            .last_mut()
            .and_then(|t| t.last_mut())
            .and_then(|r| r.last_mut())
        {
            cell.extend(spans);
        }
    }

    fn tag(&mut self, name: &str, close: bool, tag: &str) {
        let count = |n: &mut u32| {
            *n = if close {
                n.saturating_sub(1)
            } else {
                n.saturating_add(1)
            };
        };
        match name {
            "b" | "strong" => count(&mut self.bold),
            "i" | "em" => count(&mut self.italic),
            "a" => {
                self.style.link = (!close)
                    .then(|| attr(tag, "href").and_then(|u| safe_link(&u)))
                    .flatten();
            }
            "br" => self.b.push("\n", &self.style),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                self.heading = (!close).then(|| name.as_bytes()[1] - b'0');
            }
            "ul" | "ol" => {
                self.flush();
                self.item = false;
                if close {
                    self.lists.pop();
                } else if self.lists.len() < 16 {
                    self.lists.push(name == "ol");
                }
            }
            "li" => {
                self.flush();
                self.item = !close;
            }
            "pre" => {
                self.flush();
                count(&mut self.pre);
            }
            "table" => {
                if close {
                    self.end_cell();
                    let Some(mut rows) = self.tables.pop() else {
                        return;
                    };
                    rows.retain(|r| !r.is_empty());
                    if !rows.is_empty() {
                        self.b.blocks.push(Block::Table(rows));
                    }
                } else if self.tables.len() < 16 {
                    if self.tables.is_empty() {
                        self.flush();
                    } else {
                        self.end_cell();
                    }
                    self.tables.push(Vec::new());
                }
            }
            "tr" | "td" | "th" => {
                if self.tables.is_empty() {
                    return;
                }
                self.end_cell();
                if let Some(table) = self.tables.last_mut() {
                    if name == "tr" {
                        if !close {
                            table.push(Vec::new());
                        }
                    } else if !close {
                        if table.is_empty() {
                            table.push(Vec::new());
                        }
                        if let Some(row) = table.last_mut() {
                            row.push(Vec::new());
                        }
                    }
                }
            }
            "img" => {
                let alt = attr(tag, "alt").unwrap_or_default();
                match attr(tag, "src").and_then(|s| data_picture(&s, &alt)) {
                    Some(picture) if self.tables.is_empty() => {
                        self.flush();
                        self.b.blocks.push(Block::Picture(picture));
                    }
                    _ => self.b.push(&alt, &self.style),
                }
            }
            "hr" => {
                self.flush();
                self.b.blocks.push(Block::PageBreak);
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "blockquote" | "body"
            | "dt" | "dd" | "caption" | "nav" | "figure" => self.flush(),
            _ => {}
        }
        self.style.bold = self.bold > 0;
        self.style.italic = self.italic > 0;
    }

    fn text(&mut self, raw: &str) {
        let text = unescape(raw);
        if self.pre > 0 {
            self.b.push(&text, &self.style);
            return;
        }
        let mut out = String::new();
        let mut space = self
            .b
            .spans
            .last()
            .is_none_or(|s| s.text.ends_with([' ', '\n']));
        for c in text.chars() {
            if c.is_ascii_whitespace() {
                if !space {
                    out.push(' ');
                }
                space = true;
            } else {
                out.push(c);
                space = false;
            }
        }
        self.b.push(&out, &self.style);
    }
}

pub fn html(source: &str) -> Result<Vec<Block>, String> {
    let mut html = Html::default();
    let mut rest = source;
    // No tag can end after the last `>`; looked for once.
    let last = source.rfind('>').unwrap_or(0);
    while !rest.is_empty() && html.b.blocks.len() <= MAX_BLOCKS {
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.split_once("-->").map_or("", |x| x.1);
            continue;
        }
        let opens = rest.starts_with('<')
            && source.len() - rest.len() < last
            && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c));
        if !opens {
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let next = rest[first..].find('<').map_or(rest.len(), |i| i + first);
            html.text(&rest[..next]);
            rest = &rest[next..];
            continue;
        }
        let Some(end) = tag_end(rest) else { break };
        let tag = rest[1..end].trim_end_matches('/');
        rest = &rest[end + 1..];
        let close = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if !close && ["script", "style", "title", "template"].contains(&name.as_str()) {
            let closing = format!("</{name}");
            let found = rest
                .as_bytes()
                .windows(closing.len())
                .position(|w| w.eq_ignore_ascii_case(closing.as_bytes()));
            rest = found.map_or("", |i| &rest[i..]);
            continue;
        }
        html.tag(&name, close, tag);
    }
    html.flush();
    while !html.tables.is_empty() {
        html.tag("table", true, "table");
    }
    whole(html.b.blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::write;

    fn all(blocks: Result<Vec<Block>, String>) -> String {
        write::txt(&blocks.expect("read"))
    }

    #[test]
    fn more_blocks_than_the_limit_are_an_error_not_a_cut() {
        assert!(txt(&"a\n".repeat(MAX_BLOCKS + 1)).is_err());
        assert!(md(&"a\n\n".repeat(MAX_BLOCKS + 2)).is_err());
        assert!(html(&"<p>a</p>".repeat(MAX_BLOCKS + 2)).is_err());
        assert!(txt(&"a\n".repeat(MAX_BLOCKS)).is_ok());
    }

    #[test]
    fn a_stray_quote_or_an_open_tag_swallows_no_text() {
        for source in [
            "<p title=\"x>kept</p><p class=\"y\">also</p>",
            "<p class=x\">kept</p><p>also</p>",
            "<p>kept</p><p>also <b",
        ] {
            let text = all(html(source));
            assert!(
                text.contains("kept") && text.contains("also"),
                "{source}: {text}"
            );
        }
        assert!(all(html("a <b c")).contains("<b c"));
        assert_eq!(all(html("<p data-x=\"a>b\">t</p>")).trim(), "t");
    }

    #[test]
    fn unclosed_marks_take_linear_time() {
        const SIZE: usize = 16 << 20;
        /// How much smaller the input is that the large one is measured against.
        const PART: usize = 8;
        type Reader = fn(&str) -> Result<Vec<Block>, String>;
        let cases: [(&str, Reader, &str); 4] = [
            ("brackets", md, "["),
            ("no closing bracket", md, "[a]("),
            ("ampersands", html, "&"),
            ("open tags", html, "<a"),
        ];
        for (name, read, mark) in cases {
            let time = |size: usize| {
                let source = mark.repeat(size / mark.len());
                let started = std::time::Instant::now();
                read(&source).expect(name);
                started.elapsed()
            };
            let small = time(SIZE / PART);
            let large = time(SIZE);
            eprintln!("{name}: {small:?} for 2 MB, {large:?} for 16 MB");
            // Eight times the input takes eight times as long when linear, and 64 times when
            // quadratic. Below the floor the clock measures mostly noise.
            let floor = std::time::Duration::from_millis(40);
            assert!(
                large < small.max(floor) * 24,
                "{name}: {small:?} then {large:?}"
            );
        }
    }
}
