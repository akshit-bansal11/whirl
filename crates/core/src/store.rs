//! Loading and saving `config.json`. A file that cannot be used is never
//! overwritten without first being copied aside.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{CONFIG_VERSION, Config};
use crate::defaults::first_start;
use crate::validate::validate;

pub const MAX_BYTES: u64 = 1024 * 1024;

const FILE: &str = "config.json";
pub const CHANGED: &str = "config.json was changed outside Whirl. Reload to continue.";

pub struct Loaded {
    pub config: Config,
    pub problem: Option<String>,
    /// Exactly what the file held when this was made, `Some(None)` when there is none. `None`
    /// when a file is there and cannot be read.
    pub bytes: Option<Option<Vec<u8>>>,
}

/// Reads the config in `dir`. Writes the defaults there if there is no file.
pub fn load(dir: &Path) -> Loaded {
    let unusable = |reason: String| {
        Some(format!(
            "config.json could not be used: {reason}. Defaults are loaded. Your file is unchanged."
        ))
    };
    match snapshot(dir) {
        Err(reason) => Loaded {
            config: first_start(),
            problem: unusable(reason),
            bytes: None,
        },
        Ok(None) => {
            let config = first_start();
            let written = encode(&config).and_then(|bytes| {
                write(dir, &bytes, Some(&None))?;
                Ok(bytes)
            });
            let (problem, bytes) = match written {
                Ok(bytes) => (None, Some(bytes)),
                Err(e) => (
                    Some(format!(
                        "config.json could not be written: {e}. Defaults are loaded."
                    )),
                    None,
                ),
            };
            Loaded {
                config,
                problem,
                bytes: Some(bytes),
            }
        }
        Ok(Some(bytes)) => {
            let (config, problem) = match usable(&bytes) {
                Ok(config) => (config, None),
                Err(reason) => (first_start(), unusable(reason)),
            };
            Loaded {
                config,
                problem,
                bytes: Some(Some(bytes)),
            }
        }
    }
}

/// The config in `dir`, only if there is a usable file. Unlike `load`, never writes one.
pub fn read_existing(dir: &Path) -> Option<Config> {
    read(&dir.join(FILE)).ok().flatten()
}

/// The bytes of the file as it is now, `None` when there is none. Kept to notice a change made
/// outside Whirl.
pub fn snapshot(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    contents(&dir.join(FILE))
}

fn contents(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(path) {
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
) -> Result<Vec<u8>, Vec<String>> {
    if snapshot(dir).ok().as_ref() != Some(seen) {
        return Err(vec![CHANGED.to_string()]);
    }
    replace(dir, config, Some(seen))
}

/// Validates and writes `config`, keeping a copy of an unusable current file. Gives back what it
/// wrote.
pub fn save(dir: &Path, config: &Config) -> Result<Vec<u8>, Vec<String>> {
    replace(dir, config, None)
}

fn replace(
    dir: &Path,
    config: &Config,
    expected: Option<&Option<Vec<u8>>>,
) -> Result<Vec<u8>, Vec<String>> {
    validate(config)?;
    let bytes = encode(config).map_err(|e| vec![e])?;
    let current = dir.join(FILE);
    if read(&current).is_err() {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let backup = dir.join(format!("config.broken-{seconds}.json"));
        copy_private(&current, &backup).map_err(|e| vec![format!("backup failed: {e}")])?;
    }
    keep_old(dir).map_err(|e| vec![format!("backup failed: {e}")])?;
    match write(dir, &bytes, expected) {
        Ok(()) => Ok(bytes),
        Err(e) if e == CHANGED => Err(vec![e]),
        Err(e) => Err(vec![format!("save failed: {e}")]),
    }
}

/// The one copy of a file as it was with eight places a wheel, which an older build still reads.
const BEFORE_TEN: &str = "config.before-1-to-10.json";

/// Whether a file has empty places, or eight places on every wheel.
fn eight_places(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    let many = |key: &str| value[key].as_array().into_iter().flatten();
    let lists: Vec<&Vec<serde_json::Value>> = many("sets")
        .chain(many("apps"))
        .chain([&value["text"]])
        .filter_map(|wheel| wheel["slots"].as_array())
        .collect();
    lists.iter().any(|slots| slots.iter().any(|s| s.is_null()))
        || lists.iter().all(|slots| slots.len() == 8)
}

/// Copies an older file aside, once. A copy that is there is never written over.
fn keep_old(dir: &Path) -> Result<(), String> {
    let copy = dir.join(BEFORE_TEN);
    if copy.exists() {
        return Ok(());
    }
    let Some(bytes) = contents(&dir.join(FILE))?.filter(|bytes| eight_places(bytes)) else {
        return Ok(());
    };
    let temp = dir.join("config.before-1-to-10.json.tmp");
    let written = create_private(&temp).and_then(|mut file| {
        file.write_all(&bytes)?;
        file.sync_all()
    });
    written
        .and_then(|()| fs::rename(&temp, copy))
        .map_err(|e| e.to_string())
}

/// `Ok(None)` means there is no file.
fn read(path: &Path) -> Result<Option<Config>, String> {
    contents(path)?.map(|bytes| usable(&bytes)).transpose()
}

fn usable(bytes: &[u8]) -> Result<Config, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("it is larger than 1 MiB".to_string());
    }
    parse(bytes)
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

/// A new file that only this user can read, from the first moment on: the settings hold texts of
/// theirs. On Windows the folder sees to that.
fn create_private(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // One that is there would keep the rights it has. A failure shows when it is made.
        let _ = fs::remove_file(path);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }
    #[cfg(not(unix))]
    {
        File::create(path)
    }
}

fn copy_private(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut source = File::open(from)?;
        io::copy(&mut source, &mut create_private(to)?).map(drop)
    }
    #[cfg(not(unix))]
    {
        fs::copy(from, to).map(drop)
    }
}

/// Takes the other users' rights from the settings files an older build left.
fn tighten(dir: &Path) {
    #[cfg(unix)]
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        use std::os::unix::fs::PermissionsExt as _;
        let ours = entry.file_name().to_string_lossy().starts_with("config.");
        if ours && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// With `expected`, the file must still hold that just before it is replaced.
fn write(dir: &Path, bytes: &[u8], expected: Option<&Option<Vec<u8>>>) -> Result<(), String> {
    let text = |e: io::Error| e.to_string();
    fs::create_dir_all(dir).map_err(text)?;
    let temp = dir.join("config.json.tmp");
    let mut file = create_private(&temp).map_err(text)?;
    file.write_all(bytes).map_err(text)?;
    file.sync_all().map_err(text)?;
    drop(file);
    // Writing took a while: look again.
    if expected.is_some_and(|seen| snapshot(dir).ok().as_ref() != Some(seen)) {
        let _ = fs::remove_file(temp);
        return Err(CHANGED.to_string());
    }
    tighten(dir);
    // Replaces an existing file, on Windows too.
    fs::rename(temp, dir.join(FILE)).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Action, Body, Child, Slot};
    use crate::defaults::defaults;

    #[test]
    fn a_file_with_eight_places_and_gaps_is_read_without_loss() {
        let old = include_str!("../tests/fixtures/config_8_places.json");
        let config = parse(old.as_bytes()).unwrap();
        let written = serde_json::to_value(&config).unwrap();
        let mut expected: serde_json::Value = serde_json::from_str(old).unwrap();
        // Only the empty places are gone: every item is there, in its order.
        fn close_gaps(value: &mut serde_json::Value) {
            match value {
                serde_json::Value::Array(all) => {
                    all.retain(|v| !v.is_null());
                    all.iter_mut().for_each(close_gaps);
                }
                serde_json::Value::Object(map) => map.values_mut().for_each(close_gaps),
                _ => {}
            }
        }
        close_gaps(&mut expected);
        assert_eq!(written, expected);
        assert_eq!(config.sets[0].slots.len(), 7);
        assert!(!config.text.slots.is_empty() && !config.apps.is_empty());
        assert!(
            !String::from_utf8(encode(&config).unwrap())
                .unwrap()
                .contains("null")
        );
    }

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
        assert_eq!(loaded.config, first_start());
        assert_eq!(fs::read(dir.path().join(FILE)).unwrap(), bytes);
        loaded.problem.unwrap()
    }

    #[test]
    fn load_and_save_give_the_exact_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let loaded = load(dir.path());
        assert_eq!(loaded.bytes, Some(Some(fs::read(&file).unwrap())));
        let written = save(dir.path(), &defaults()).unwrap();
        assert_eq!(written, fs::read(&file).unwrap());
        // Changed between the first look and the rename.
        let stale = Some(b"older".to_vec());
        assert_eq!(
            write(dir.path(), b"mine", Some(&stale)),
            Err(CHANGED.to_string())
        );
        assert_eq!(fs::read(&file).unwrap(), written);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.bytes, None);
        assert!(loaded.problem.is_some());
        assert!(dir.path().join(FILE).is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_the_settings_and_their_copies() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let open = |path: &Path| {
            fs::write(path, b"{ old").unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
        };
        save(dir.path(), &defaults()).unwrap();
        assert_eq!(mode(&file), 0o600);
        let earlier = dir.path().join(BEFORE_TEN);
        open(&earlier);
        open(&file);
        save(dir.path(), &defaults()).unwrap();
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(&earlier), 0o600);
        let copy = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains("config.broken-"))
            .unwrap();
        assert_eq!(mode(&copy), 0o600);
    }

    #[test]
    fn missing_file_writes_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("Whirl");
        let loaded = load(&nested);
        assert_eq!(loaded.problem, None);
        assert_eq!(loaded.config, first_start());
        assert_eq!(read(&nested.join(FILE)), Ok(Some(first_start())));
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
    fn an_older_file_is_copied_once_before_it_is_rewritten() {
        let old = include_bytes!("../tests/fixtures/config_8_places.json");
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), old).unwrap();
        let mut config = load(dir.path()).config;
        save(dir.path(), &config).unwrap();
        let copy = dir.path().join(BEFORE_TEN);
        assert_eq!(fs::read(&copy).unwrap(), old);
        config.hotkey = "Ctrl+Space".to_string();
        save(dir.path(), &config).unwrap();
        fs::write(dir.path().join(FILE), old).unwrap();
        save(dir.path(), &config).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), old);
    }

    #[test]
    fn a_new_file_is_not_copied() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = defaults();
        config.sets[0].slots.truncate(3);
        save(dir.path(), &config).unwrap();
        save(dir.path(), &config).unwrap();
        assert!(!dir.path().join(BEFORE_TEN).exists());
    }

    #[test]
    fn an_older_file_that_cannot_be_copied_is_not_rewritten() {
        let old = include_bytes!("../tests/fixtures/config_8_places.json");
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), old).unwrap();
        // A folder where the copy is first written.
        fs::create_dir(dir.path().join("config.before-1-to-10.json.tmp")).unwrap();
        let errors = save(dir.path(), &defaults()).unwrap_err();
        assert!(errors[0].starts_with("backup failed: "), "{errors:?}");
        assert_eq!(fs::read(dir.path().join(FILE)).unwrap(), old);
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
        let ring: Vec<Child> = (0..10)
            .map(|i| Child {
                id: format!("c{i}"),
                label: "Paste".to_string(),
                icon: "Copy".to_string(),
                action: Some(Action::Paste {
                    text: "a".repeat(10_000),
                }),
                items: Vec::new(),
            })
            .collect();
        let mut config = defaults();
        for set in &mut config.sets {
            for (i, slot) in set.slots.iter_mut().enumerate() {
                *slot = Slot {
                    id: format!("s{i}"),
                    label: "Paste".to_string(),
                    icon: "Copy".to_string(),
                    body: Body::Ring(ring.clone()),
                };
            }
        }
        assert_eq!(
            save(dir.path(), &config),
            Err(vec!["config is larger than 1 MiB".to_string()])
        );
        assert!(!dir.path().join(FILE).exists());
    }
}
