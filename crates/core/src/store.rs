//! Loading and saving `config.json`. A file that cannot be used is never
//! overwritten without first being copied aside.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{CONFIG_VERSION, Config};
use crate::defaults::defaults;
use crate::validate::validate;

pub const MAX_BYTES: u64 = 1024 * 1024;

const FILE: &str = "config.json";
pub const CHANGED: &str = "config.json was changed outside Whirl. Reload to continue.";

pub struct Loaded {
    pub config: Config,
    pub problem: Option<String>,
}

/// Reads the config in `dir`. Writes the defaults there if there is no file.
pub fn load(dir: &Path) -> Loaded {
    match read(&dir.join(FILE)) {
        Ok(Some(config)) => Loaded {
            config,
            problem: None,
        },
        Ok(None) => {
            let config = defaults();
            let problem = encode(&config)
                .and_then(|bytes| write(dir, &bytes).map_err(|e| e.to_string()))
                .err()
                .map(|e| format!("config.json could not be written: {e}. Defaults are loaded."));
            Loaded { config, problem }
        }
        Err(reason) => Loaded {
            config: defaults(),
            problem: Some(format!(
                "config.json could not be used: {reason}. Defaults are loaded. Your file is unchanged."
            )),
        },
    }
}

/// The bytes of the file as it is now, `None` when there is none. Kept to notice a change made
/// outside Whirl.
pub fn snapshot(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(dir.join(FILE)) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

/// `save`, unless the file is no longer what `seen` holds or cannot be read.
pub fn save_unchanged(
    dir: &Path,
    config: &Config,
    seen: &Option<Vec<u8>>,
) -> Result<(), Vec<String>> {
    if snapshot(dir).ok().as_ref() != Some(seen) {
        return Err(vec![CHANGED.to_string()]);
    }
    save(dir, config)
}

/// Validates and writes `config`, keeping a copy of an unusable current file.
pub fn save(dir: &Path, config: &Config) -> Result<(), Vec<String>> {
    validate(config)?;
    let bytes = encode(config).map_err(|e| vec![e])?;
    let current = dir.join(FILE);
    if read(&current).is_err() {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let backup = dir.join(format!("config.broken-{seconds}.json"));
        fs::copy(&current, backup).map_err(|e| vec![format!("backup failed: {e}")])?;
    }
    write(dir, &bytes).map_err(|e| vec![format!("save failed: {e}")])
}

/// `Ok(None)` means there is no file.
fn read(path: &Path) -> Result<Option<Config>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("it is larger than 1 MiB".to_string());
    }
    parse(&bytes).map(Some)
}

fn parse(bytes: &[u8]) -> Result<Config, String> {
    // Some Windows editors start a UTF-8 file with a byte order mark.
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    // The version is read first: a newer file may have fields this build rejects.
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let version = value.get("version").and_then(serde_json::Value::as_u64);
    if version.is_some_and(|v| v > u64::from(CONFIG_VERSION)) {
        return Err("made by a newer Whirl".to_string());
    }
    // Parsed from the bytes again, which rejects duplicate keys; `Value` keeps the last.
    let config: Config = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    validate(&config).map_err(|mut errors| errors.swap_remove(0))?;
    Ok(config)
}

/// Refuses a result that `load` would reject for its size.
fn encode(config: &Config) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("config is larger than 1 MiB".to_string());
    }
    Ok(bytes)
}

fn write(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join("config.json.tmp");
    let mut file = File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // Replaces an existing file, on Windows too.
    fs::rename(temp, dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Body, Child, Slot};

    fn backups(dir: &Path) -> Vec<Vec<u8>> {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                name.starts_with("config.broken-")
            })
            .map(|path| fs::read(path).unwrap())
            .collect()
    }

    /// Loads a file holding `bytes` and returns the problem, checking nothing changed.
    fn problem_for(bytes: &[u8]) -> String {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), bytes).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.config, defaults());
        assert_eq!(fs::read(dir.path().join(FILE)).unwrap(), bytes);
        loaded.problem.unwrap()
    }

    #[test]
    fn missing_file_writes_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("Whirl");
        let loaded = load(&nested);
        assert_eq!(loaded.problem, None);
        assert_eq!(loaded.config, defaults());
        assert_eq!(read(&nested.join(FILE)), Ok(Some(defaults())));
    }

    #[test]
    fn bad_json_is_left_untouched() {
        let problem = problem_for(b"{ not json");
        assert!(problem.starts_with("config.json could not be used: "));
        assert!(problem.ends_with(". Defaults are loaded. Your file is unchanged."));
    }

    #[test]
    fn newer_version_is_reported() {
        let problem = problem_for(br#"{"version":2,"somethingNew":true}"#);
        assert_eq!(
            problem,
            "config.json could not be used: made by a newer Whirl. Defaults are loaded. Your file is unchanged."
        );
    }

    #[test]
    fn invalid_config_is_not_used() {
        let mut config = defaults();
        config.hotkey = "KeyQ".to_string();
        let problem = problem_for(&serde_json::to_vec(&config).unwrap());
        assert!(problem.contains("hotkey: "));
    }

    #[test]
    fn byte_order_mark_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = "\u{feff}".as_bytes().to_vec();
        bytes.extend(serde_json::to_vec(&defaults()).unwrap());
        fs::write(dir.path().join(FILE), bytes).unwrap();
        assert_eq!(load(dir.path()).problem, None);
    }

    #[test]
    fn oversized_file_is_not_used() {
        let mut bytes = serde_json::to_vec(&defaults()).unwrap();
        bytes.resize(MAX_BYTES as usize + 1, b' ');
        assert!(problem_for(&bytes).contains("larger than 1 MiB"));
    }

    #[test]
    fn unreadable_file_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        assert!(load(dir.path()).problem.is_some());
        assert!(save(dir.path(), &defaults()).is_err());
        assert!(dir.path().join(FILE).is_dir());
    }

    #[test]
    fn save_over_a_broken_file_backs_it_up() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), b"{ not json").unwrap();
        save(dir.path(), &defaults()).unwrap();
        assert_eq!(backups(dir.path()), [b"{ not json".to_vec()]);
        assert_eq!(load(dir.path()).problem, None);
    }

    #[test]
    fn round_trip_without_backup() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &defaults()).unwrap();
        let mut config = defaults();
        config.hotkey = "Ctrl+Space".to_string();
        save(dir.path(), &config).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.problem, None);
        assert_eq!(loaded.config, config);
        assert!(backups(dir.path()).is_empty());
    }

    #[test]
    fn a_file_changed_outside_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &defaults()).unwrap();
        let seen = snapshot(dir.path()).unwrap();
        save_unchanged(dir.path(), &defaults(), &seen).unwrap();
        fs::write(dir.path().join(FILE), b"{ edited by hand").unwrap();
        let refused = save_unchanged(dir.path(), &defaults(), &seen);
        assert_eq!(refused, Err(vec![CHANGED.to_string()]));
        assert_eq!(
            fs::read(dir.path().join(FILE)).unwrap(),
            b"{ edited by hand"
        );
        fs::remove_file(dir.path().join(FILE)).unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        assert!(save_unchanged(dir.path(), &defaults(), &seen).is_err());
    }

    #[test]
    fn invalid_config_is_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = defaults();
        config.version = 2;
        assert!(save(dir.path(), &config).is_err());
        assert!(!dir.path().join(FILE).exists());
    }

    #[test]
    fn config_too_large_to_load_is_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let ring: Vec<Child> = (0..8)
            .map(|i| Child {
                id: format!("c{i}"),
                label: "Paste".to_string(),
                icon: "Copy".to_string(),
                action: Action::Paste {
                    text: "a".repeat(10_000),
                },
            })
            .collect();
        let mut config = defaults();
        for set in &mut config.sets {
            for (i, slot) in set.slots.iter_mut().enumerate() {
                *slot = Some(Slot {
                    id: format!("s{i}"),
                    label: "Paste".to_string(),
                    icon: "Copy".to_string(),
                    body: Body::Ring(ring.clone()),
                });
            }
        }
        assert_eq!(
            save(dir.path(), &config),
            Err(vec!["config is larger than 1 MiB".to_string()])
        );
        assert!(!dir.path().join(FILE).exists());
    }
}
