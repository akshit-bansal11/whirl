//! The one document model that every reader makes and every writer takes.

/// A run of text in one style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    Item {
        level: u8,
        ordered: bool,
        spans: Vec<Span>,
    },
    /// Rows of cells.
    Table(Vec<Vec<Vec<Span>>>),
    Picture(Picture),
    PageBreak,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub alt: String,
}

impl Picture {
    /// Only formats that every writer can hold, told by the first bytes.
    pub fn kind(&self) -> Option<&'static str> {
        match self.bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => Some("png"),
            [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
            [b'G', b'I', b'F', b'8', ..] => Some("gif"),
            _ => None,
        }
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        let b = &self.bytes;
        let be = |at: usize, n: usize| {
            b.get(at..at + n)
                .map(|s| s.iter().fold(0u32, |v, &x| v << 8 | u32::from(x)))
        };
        let found = match self.kind() {
            Some("png") => be(16, 4).zip(be(20, 4)),
            Some("gif") if b.len() > 9 => Some((
                u32::from(u16::from_le_bytes([b[6], b[7]])),
                u32::from(u16::from_le_bytes([b[8], b[9]])),
            )),
            Some("jpeg") => {
                let mut at = 2;
                loop {
                    let (Some(marker), Some(length)) = (be(at, 2), be(at + 2, 2)) else {
                        break None;
                    };
                    let m = marker & 0xff;
                    if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
                        break be(at + 7, 2).zip(be(at + 5, 2));
                    }
                    at += 2 + length as usize;
                }
            }
            _ => None,
        };
        found
            .filter(|&(w, h)| w > 0 && h > 0 && w < 100_000 && h < 100_000)
            .unwrap_or((400, 300))
    }
}

/// A link a reader may keep: to the web, to mail, or inside the document. Never to a file.
pub fn safe_link(url: &str) -> Option<String> {
    let url = url.trim();
    // Nothing that could end a link early in a written file and start a tag.
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '<' || c == '>')
    {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "#"]
        .iter()
        .any(|p| lower.starts_with(p))
        .then(|| url.to_string())
}

pub fn plain(text: impl Into<String>) -> Vec<Span> {
    vec![Span {
        text: text.into(),
        ..Span::default()
    }]
}

pub fn words(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// Gathers spans into blocks while a reader walks its file.
#[derive(Default)]
pub struct Builder {
    pub blocks: Vec<Block>,
    pub spans: Vec<Span>,
}

impl Builder {
    pub fn push(&mut self, text: &str, style: &Span) {
        if text.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last)
                if last.bold == style.bold
                    && last.italic == style.italic
                    && last.link == style.link =>
            {
                last.text.push_str(text);
            }
            _ => self.spans.push(Span {
                text: text.to_string(),
                ..style.clone()
            }),
        }
    }

    /// The spans so far, without space at the ends; nothing if only space is left.
    pub fn take(&mut self) -> Option<Vec<Span>> {
        let mut spans = std::mem::take(&mut self.spans);
        if let Some(first) = spans.first_mut() {
            first.text = first.text.trim_start().to_string();
        }
        if let Some(last) = spans.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        spans.retain(|s| !s.text.is_empty());
        (!spans.is_empty()).then_some(spans)
    }

    pub fn end(&mut self, make: impl FnOnce(Vec<Span>) -> Block) {
        if let Some(spans) = self.take() {
            self.blocks.push(make(spans));
        }
    }

    pub fn para(&mut self) {
        self.end(Block::Para);
    }
}
