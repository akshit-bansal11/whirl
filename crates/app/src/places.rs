//! The folders Whirl keeps things in. Each system fills [`Places`] in its own way.

use std::ffi::OsString;
use std::path::PathBuf;

/// `config` holds `config.json`; logs, own icons and add-ons lie under `data`.
#[derive(Clone, Debug, PartialEq)]
pub struct Places {
    pub config: PathBuf,
    pub data: PathBuf,
}

/// An environment value that names a folder. A relative one is ignored, as the XDG standard
/// says. `has_root`, not `is_absolute`: a test on Windows reads `/home/a` the same way.
fn rooted(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.has_root())
}

/// `~/Library/Application Support/Whirl` for both, from `$HOME`.
pub fn macos(home: Option<OsString>) -> Option<Places> {
    let dir = rooted(home)?.join("Library/Application Support/Whirl");
    Some(Places {
        config: dir.clone(),
        data: dir,
    })
}

/// `whirl` under `$XDG_CONFIG_HOME` (else `~/.config`) and `$XDG_DATA_HOME` (else
/// `~/.local/share`).
pub fn linux(
    config_home: Option<OsString>,
    data_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<Places> {
    let home = rooted(home);
    let pick = |set, fallback: &str| {
        rooted(set)
            .or_else(|| Some(home.as_ref()?.join(fallback)))
            .map(|dir| dir.join("whirl"))
    };
    Some(Places {
        config: pick(config_home, ".config")?,
        data: pick(data_home, ".local/share")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(value: &str) -> Option<OsString> {
        Some(value.into())
    }

    fn places(config: &str, data: &str) -> Option<Places> {
        Some(Places {
            config: config.into(),
            data: data.into(),
        })
    }

    #[test]
    fn macos_has_one_folder_in_application_support() {
        let dir = "/Users/a/Library/Application Support/Whirl";
        assert_eq!(macos(set("/Users/a")), places(dir, dir));
        assert_eq!(macos(set("a")), None);
        assert_eq!(macos(None), None);
    }

    #[test]
    fn linux_follows_xdg() {
        let usual = places("/home/a/.config/whirl", "/home/a/.local/share/whirl");
        assert_eq!(linux(None, None, set("/home/a")), usual);
        assert_eq!(
            linux(set("/c"), set("/d"), set("/home/a")),
            places("/c/whirl", "/d/whirl")
        );
        // Relative and empty values are ignored.
        assert_eq!(linux(set("c"), set(""), set("/home/a")), usual);
        // No home is needed when both are set, and nothing is guessed without one.
        assert_eq!(
            linux(set("/c"), set("/d"), None),
            places("/c/whirl", "/d/whirl")
        );
        assert_eq!(linux(set("/c"), None, set("a")), None);
    }
}
