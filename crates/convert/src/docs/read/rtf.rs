use super::*;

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
