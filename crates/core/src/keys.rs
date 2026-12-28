//! Keyboard shortcuts as written in the config, turned into virtual key codes.

/// One press: the modifiers held down and the key tapped.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub mods: Vec<u16>,
    pub key: u16,
}

const MAX_CHORDS: usize = 4;

/// Parses 1 to 4 chords separated by whitespace, such as `Ctrl+; A`. Names ignore case.
pub fn parse(s: &str) -> Result<Vec<Chord>, String> {
    let chords = s
        .split_whitespace()
        .map(chord)
        .collect::<Result<Vec<_>, _>>()?;
    if !(1..=MAX_CHORDS).contains(&chords.len()) {
        return Err(format!("must have 1 to {MAX_CHORDS} shortcuts"));
    }
    Ok(chords)
}

/// Keys that `SendInput` must flag as extended, so they are not read as numpad keys.
pub fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B)
}

fn chord(s: &str) -> Result<Chord, String> {
    let mut parts: Vec<&str> = s.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let key = key(name).ok_or_else(|| format!("unknown key \"{name}\""))?;
    let mods = parts
        .into_iter()
        .map(|part| modifier(part).ok_or_else(|| format!("unknown modifier \"{part}\"")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Chord { mods, key })
}

fn modifier(name: &str) -> Option<u16> {
    Some(match name.to_ascii_lowercase().as_str() {
        "ctrl" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" => 0x5B,
        _ => return None,
    })
}

fn key(name: &str) -> Option<u16> {
    let name = name.to_ascii_lowercase();
    // The codes of A to Z and 0 to 9 are their uppercase ASCII values.
    if let [c] = name.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(u16::from(c.to_ascii_uppercase()));
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| 0x70 + n - 1);
    }
    Some(match name.as_str() {
        "enter" => 0x0D,
        "tab" => 0x09,
        "esc" => 0x1B,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::defaults::defaults;

    fn shortcuts(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(keys)) = map.get("keys") {
                    found.push(keys.clone());
                }
                map.values().for_each(|v| shortcuts(v, found));
            }
            Value::Array(items) => items.iter().for_each(|v| shortcuts(v, found)),
            _ => {}
        }
    }

    #[test]
    fn every_default_shortcut_parses() {
        let mut found = Vec::new();
        shortcuts(&serde_json::to_value(defaults()).unwrap(), &mut found);
        assert!(found.iter().any(|keys| keys == "Ctrl+; A"));
        for keys in found {
            assert!(parse(&keys).is_ok(), "{keys:?}");
        }
    }

    #[test]
    fn two_chords() {
        let chords = parse("Ctrl+; A").unwrap();
        assert_eq!(
            chords,
            [
                Chord {
                    mods: vec![0x11],
                    key: 0xBA
                },
                Chord {
                    mods: vec![],
                    key: 0x41
                },
            ]
        );
    }

    #[test]
    fn names_ignore_case() {
        let chords = parse("WIN+shift+f24").unwrap();
        assert_eq!(
            chords,
            [Chord {
                mods: vec![0x5B, 0x10],
                key: 0x87
            }]
        );
        assert_eq!(parse("f").unwrap()[0].key, 0x46);
        assert_eq!(parse("Alt+0").unwrap()[0].key, 0x30);
        assert_eq!(parse("pagedown").unwrap()[0].key, 0x22);
    }

    #[test]
    fn bad_shortcuts_fail() {
        let bad = [
            "",
            "  ",
            "Ctrl+",
            "+A",
            "Foo+A",
            "Ctrl",
            "F0",
            "F25",
            "A B C D E",
        ];
        for s in bad {
            assert!(parse(s).is_err(), "{s:?}");
        }
    }

    #[test]
    fn extended_keys() {
        for vk in [0x21, 0x28, 0x2D, 0x2E, 0x5B] {
            assert!(is_extended(vk), "{vk:#x}");
        }
        for vk in [0x20, 0x29, 0x41, 0x11] {
            assert!(!is_extended(vk), "{vk:#x}");
        }
    }
}
