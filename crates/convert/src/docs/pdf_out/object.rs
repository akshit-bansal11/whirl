//! The few PDF objects this writer needs: numbered objects, streams, the table and the trailer.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

/// The most one PDF may grow to.
const MAX_OUTPUT: usize = 512 << 20;

pub struct Pdf {
    out: Vec<u8>,
    /// Where object `n + 1` starts.
    offsets: Vec<usize>,
}

impl Pdf {
    pub fn new() -> Pdf {
        Pdf {
            out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(),
            offsets: Vec::new(),
        }
    }

    /// A number for an object that is written later.
    pub fn id(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len()
    }

    fn open(&mut self, id: usize) -> Result<(), String> {
        if self.out.len() > MAX_OUTPUT {
            return Err("The PDF would be too large".into());
        }
        self.offsets[id - 1] = self.out.len();
        self.out.extend(format!("{id} 0 obj\n").bytes());
        Ok(())
    }

    pub fn object(&mut self, id: usize, body: &str) -> Result<(), String> {
        self.open(id)?;
        self.out.extend(body.bytes());
        self.out.extend(b"\nendobj\n");
        Ok(())
    }

    /// `entries` go into the stream's dictionary, which gets its length here.
    pub fn raw_stream(&mut self, id: usize, entries: &str, data: &[u8]) -> Result<(), String> {
        self.open(id)?;
        self.out
            .extend(format!("<< {entries} /Length {} >>\nstream\n", data.len()).bytes());
        self.out.extend(data);
        self.out.extend(b"\nendstream\nendobj\n");
        Ok(())
    }

    /// A stream packed with Flate.
    pub fn stream(&mut self, id: usize, entries: &str, data: &[u8]) -> Result<(), String> {
        let mut packer = ZlibEncoder::new(Vec::new(), Compression::default());
        let packed = packer
            .write_all(data)
            .and_then(|()| packer.finish())
            .map_err(|_| "The PDF could not be written")?;
        self.raw_stream(id, &format!("{entries} /Filter /FlateDecode"), &packed)
    }

    pub fn finish(mut self, root: usize, info: usize) -> Vec<u8> {
        let table = self.out.len();
        let count = self.offsets.len() + 1;
        self.out
            .extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
        for offset in &self.offsets {
            self.out.extend(format!("{offset:010} 00000 n \n").bytes());
        }
        self.out.extend(
            format!(
                "trailer\n<< /Size {count} /Root {root} 0 R /Info {info} 0 R >>\nstartxref\n{table}\n%%EOF\n"
            )
            .bytes(),
        );
        self.out
    }
}

/// UTF-16BE as hex digits, the form of text strings and of `ToUnicode` values.
pub fn utf16_hex(text: &str) -> String {
    text.encode_utf16().map(|u| format!("{u:04X}")).collect()
}

/// A text string of a dictionary.
pub fn text_string(text: &str) -> String {
    format!("<FEFF{}>", utf16_hex(text))
}

/// Bytes as a literal string.
pub fn literal(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            _ => {
                let mut bytes = [0; 4];
                for b in c.encode_utf8(&mut bytes).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
        }
    }
    out.push(')');
    out
}
