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
        // What the other systems print on the same keys, and so what is stored there.
        "option" if cfg!(target_os = "macos") => 0x12,
        "cmd" if cfg!(target_os = "macos") => 0x5B,
        "super" if cfg!(target_os = "linux") => 0x5B,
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

/// The keys of a registered shortcut, each as the codes that count for it. Pause sends its
/// release at once, so only its modifiers can be held.
fn keys_of((mods, vk): (u32, u16)) -> impl Iterator<Item = [u16; 2]> {
    [
        (0x1, [0x12; 2]),
        (0x2, [0x11; 2]),
        (0x4, [0x10; 2]),
        (0x8, [0x5B, 0x5C]),
    ]
    .into_iter()
    .filter(move |&(flag, _)| mods & flag != 0)
    .map(|(_, codes)| codes)
    .chain((!matches!(vk, 0x13 | 0x03)).then_some([vk; 2]))
}

/// Whether the whole shortcut is held, by the key state `down` reads.
pub fn all_down(chord: (u32, u16), down: impl Fn(u16) -> bool) -> bool {
    keys_of(chord).all(|codes| codes.into_iter().any(&down))
}

/// Whether any key of the shortcut is still down.
pub fn any_down(chord: (u32, u16), down: impl Fn(u16) -> bool) -> bool {
    keys_of(chord).any(|codes| codes.into_iter().any(&down))
}

/// The config's shortcut, such as `Alt+KeyQ`: the modifier flags of `RegisterHotKey` and the
/// virtual key code. Names are the ones the settings page records, and their short forms.
pub fn accelerator(s: &str) -> Result<(u32, u16), String> {
    let mut parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let name = parts.pop().unwrap_or_default().to_ascii_uppercase();
    let mut mods = 0;
    for part in parts {
        mods |= match part.to_ascii_uppercase().as_str() {
            "ALT" | "OPTION" => 0x1,
            "CTRL" | "CONTROL" | "CMDORCTRL" | "CMDORCONTROL" | "COMMANDORCTRL"
            | "COMMANDORCONTROL" => 0x2,
            "SHIFT" => 0x4,
            "SUPER" | "WIN" | "META" | "CMD" | "COMMAND" => 0x8,
            _ => return Err(format!("unknown modifier \"{part}\"")),
        };
    }
    // Ctrl+Pause reaches Windows as Break.
    if name.starts_with("PAUSE") && mods & 0x2 != 0 {
        return Ok((mods, 0x03));
    }
    let vk = accelerator_key(&name).ok_or_else(|| format!("unknown key \"{name}\""))?;
    Ok((mods, vk))
}

fn accelerator_key(name: &str) -> Option<u16> {
    let short = name
        .strip_prefix("KEY")
        .or_else(|| name.strip_prefix("DIGIT"))
        .unwrap_or(name);
    if let [c] = short.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(u16::from(*c));
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| 0x70 + n - 1);
    }
    let digit = name
        .strip_prefix("NUMPAD")
        .or_else(|| name.strip_prefix("NUM"))
        .and_then(|n| n.parse::<u16>().ok());
    if let Some(n) = digit {
        return (n <= 9).then(|| 0x60 + n);
    }
    Some(match name {
        "BACKQUOTE" | "`" => 0xC0,
        "BACKSLASH" | "\\" | "INTLYEN" => 0xDC,
        "BRACKETLEFT" | "[" => 0xDB,
        "BRACKETRIGHT" | "]" => 0xDD,
        "COMMA" | "," => 0xBC,
        "EQUAL" | "=" => 0xBB,
        "MINUS" | "-" => 0xBD,
        "PERIOD" | "." => 0xBE,
        "QUOTE" | "'" => 0xDE,
        "SEMICOLON" | ";" => 0xBA,
        "SLASH" | "/" => 0xBF,
        "INTLBACKSLASH" | "INTLRO" => 0xE2,
        "BACKSPACE" => 0x08,
        "TAB" => 0x09,
        "NUMPADCLEAR" | "NUMCLEAR" => 0x0C,
        "ENTER" | "NUMPADENTER" | "NUMENTER" => 0x0D,
        "PAUSE" | "PAUSEBREAK" | "MEDIAPAUSE" => 0x13,
        "CAPSLOCK" => 0x14,
        "KANAMODE" => 0x15,
        "CONVERT" => 0x1C,
        "NONCONVERT" => 0x1D,
        "ESCAPE" | "ESC" => 0x1B,
        "SPACE" => 0x20,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "ARROWLEFT" | "LEFT" => 0x25,
        "ARROWUP" | "UP" => 0x26,
        "ARROWRIGHT" | "RIGHT" => 0x27,
        "ARROWDOWN" | "DOWN" => 0x28,
        "PRINTSCREEN" => 0x2C,
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        "HELP" => 0x2F,
        "CONTEXTMENU" => 0x5D,
        "SLEEP" => 0x5F,
        "NUMPADMULTIPLY" | "NUMMULTIPLY" => 0x6A,
        "NUMPADADD" | "NUMADD" | "NUMPADPLUS" | "NUMPLUS" => 0x6B,
        "NUMPADCOMMA" => 0x6C,
        "NUMPADSUBTRACT" | "NUMSUBTRACT" => 0x6D,
        "NUMPADDECIMAL" | "NUMDECIMAL" => 0x6E,
        "NUMPADDIVIDE" | "NUMDIVIDE" => 0x6F,
        "NUMLOCK" => 0x90,
        "SCROLLLOCK" => 0x91,
        "NUMPADEQUAL" | "NUMEQUAL" => 0x92,
        "BROWSERBACK" => 0xA6,
        "BROWSERFORWARD" => 0xA7,
        "BROWSERREFRESH" => 0xA8,
        "BROWSERSTOP" => 0xA9,
        "BROWSERSEARCH" => 0xAA,
        "BROWSERFAVORITES" => 0xAB,
        "BROWSERHOME" => 0xAC,
        "AUDIOVOLUMEMUTE" | "VOLUMEMUTE" => 0xAD,
        "AUDIOVOLUMEDOWN" | "VOLUMEDOWN" => 0xAE,
        "AUDIOVOLUMEUP" | "VOLUMEUP" => 0xAF,
        "MEDIATRACKNEXT" | "MEDIANEXTTRACK" => 0xB0,
        "MEDIATRACKPREVIOUS" | "MEDIAPREVIOUSTRACK" => 0xB1,
        "MEDIASTOP" => 0xB2,
        "MEDIAPLAYPAUSE" => 0xB3,
        "LAUNCHMAIL" => 0xB4,
        "MEDIASELECT" | "LAUNCHMEDIAPLAYER" => 0xB5,
        "LAUNCHAPP1" | "LAUNCHAPPLICATION1" | "MYCOMPUTER" => 0xB6,
        "LAUNCHAPP2" | "LAUNCHAPPLICATION2" | "CALCULATOR" => 0xB7,
        "MEDIAPLAY" => 0xFA,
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
    fn a_shortcut_is_let_go_when_one_of_its_keys_is_up() {
        for (text, held) in [
            ("Alt+KeyQ", &[0x12, 0x51][..]),
            ("Ctrl+Shift+F5", &[0x11, 0x10, 0x74]),
            ("Super+Space", &[0x5C, 0x20]),
            ("Ctrl+Pause", &[0x11]),
        ] {
            let chord = accelerator(text).expect("a shortcut");
            assert!(all_down(chord, |vk| held.contains(&vk)), "{text}");
            for up in held {
                let down = |vk| vk != *up && held.contains(&vk);
                assert!(!all_down(chord, down), "{text} without {up}");
            }
            assert!(!any_down(chord, |_| false), "{text}");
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
    fn accelerators() {
        assert_eq!(accelerator("Alt+KeyQ"), Ok((0x1, 0x51)));
        assert_eq!(accelerator("ctrl+shift+Space"), Ok((0x6, 0x20)));
        assert_eq!(accelerator("SUPER+Digit1"), Ok((0x8, 0x31)));
        assert_eq!(accelerator("Win+Period"), Ok((0x8, 0xBE)));
        assert_eq!(accelerator("Control+F5"), Ok((0x2, 0x74)));
        assert_eq!(accelerator("Alt+Numpad7"), Ok((0x1, 0x67)));
        assert_eq!(accelerator("Alt+ArrowUp"), Ok((0x1, 0x26)));
        assert_eq!(accelerator("Ctrl+Pause"), Ok((0x2, 0x03)));
        for bad in [
            "",
            "Alt+",
            "Foo+KeyQ",
            "Alt+F25",
            "Alt+Ctrl",
            "Alt+Numpad10",
        ] {
            assert!(accelerator(bad).is_err(), "{bad:?}");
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
