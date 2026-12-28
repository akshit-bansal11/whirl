//! Reading text files of unknown encoding, and writing them in a chosen one.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

/// A byte order mark decides first, then valid UTF-8, then Windows-1252, which maps every byte.
pub fn decode(bytes: &[u8]) -> String {
    let (encoding, skip) = Encoding::for_bom(bytes).unwrap_or_else(|| {
        let utf8 = std::str::from_utf8(bytes).is_ok();
        (if utf8 { UTF_8 } else { WINDOWS_1252 }, 0)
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
            let (bytes, _, lost) = WINDOWS_1252.encode(text);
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
        "ansi" => WINDOWS_1252.decode(bytes).0.into_owned(),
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
        assert!(encode("Ω", "ansi").is_err());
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
