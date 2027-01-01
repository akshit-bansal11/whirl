//! Reading text files of unknown encoding, and writing them in a chosen one.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
#[cfg(windows)]
use windows::Win32::Globalization::GetACP;

/// The encoding of a Windows code page number.
pub fn codepage(page: u32) -> Option<&'static Encoding> {
    let label = match page {
        874 => "windows-874",
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        1250..=1258 => return Encoding::for_label(format!("windows-{page}").as_bytes()),
        65001 => "utf-8",
        _ => return None,
    };
    Encoding::for_label(label.as_bytes())
}

/// What this computer takes text of no stated encoding to be.
#[cfg(not(windows))]
pub fn system_page() -> &'static Encoding {
    WINDOWS_1252
}

/// What this computer takes text of no stated encoding to be.
#[cfg(windows)]
pub fn system_page() -> &'static Encoding {
    // SAFETY: a plain getter.
    codepage(unsafe { GetACP() }).unwrap_or(WINDOWS_1252)
}

/// A byte order mark decides first, then valid UTF-8, then the system's code page.
pub fn decode(bytes: &[u8]) -> String {
    decode_or(bytes, system_page())
}

fn decode_or(bytes: &[u8], fallback: &'static Encoding) -> String {
    let (encoding, skip) = Encoding::for_bom(bytes).unwrap_or_else(|| {
        let utf8 = std::str::from_utf8(bytes).is_ok();
        (if utf8 { UTF_8 } else { fallback }, 0)
    });
    encoding
        .decode_without_bom_handling(&bytes[skip..])
        .0
        .into_owned()
}

/// `id` is one of `utf8`, `utf8bom`, `utf16`, `ansi`.
pub fn encode(text: &str, id: &str) -> Result<Vec<u8>, String> {
    Ok(match id {
        "utf8bom" => [b"\xef\xbb\xbf", text.as_bytes()].concat(),
        "utf16" => std::iter::once(0xfeff_u16)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
        "ansi" => {
            let (bytes, _, lost) = system_page().encode(text);
            if lost {
                return Err("the text has letters that ANSI cannot hold".into());
            }
            bytes.into_owned()
        }
        _ => text.as_bytes().to_vec(),
    })
}

/// Named so that a UTF-16 input without a mark can still be asked for.
pub fn decode_as(bytes: &[u8], id: &str) -> String {
    match id {
        "utf16" => {
            let be = bytes.starts_with(b"\xfe\xff");
            let e = if be { UTF_16BE } else { UTF_16LE };
            e.decode(bytes).0.into_owned()
        }
        "ansi" => system_page().decode(bytes).0.into_owned(),
        _ => decode(bytes),
    }
}

/// For XML that names its own encoding, as FB2 books in Windows-1251 do.
pub fn decode_declared(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let label = head
        .split_once("encoding=")
        .and_then(|x| x.1.get(1..))
        .and_then(|x| x.split(['"', '\'']).next());
    match label.and_then(|l| Encoding::for_label(l.as_bytes())) {
        Some(e) if e != UTF_8 => e.decode(bytes).0.into_owned(),
        _ => decode(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for id in ["utf8", "utf8bom", "utf16", "ansi"] {
            assert_eq!(decode(&encode("café", id).unwrap()), "café", "{id}");
        }
        assert!(encode("漢Ω\u{e000}", "ansi").is_err());
    }

    #[test]
    fn other_text_is_read_in_the_given_code_page() {
        let cyrillic = codepage(1251).expect("known");
        assert_eq!(decode_or(&[0xcf, 0xf0], cyrillic), "Пр");
        assert_eq!(decode_or("é".as_bytes(), cyrillic), "é");
    }
}
