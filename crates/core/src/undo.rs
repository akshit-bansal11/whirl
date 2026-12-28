//! What undo may recycle: only the files Whirl made and nobody has touched since.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The relative path, length and modification time (ms) of every file.
#[derive(Clone, Debug, PartialEq)]
pub struct Fingerprint(Vec<(String, u64, u128)>);

pub struct Created {
    pub path: PathBuf,
    pub print: Fingerprint,
}

/// A file has one entry named "". A folder has one per file inside it, sorted.
pub fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let mut entries = Vec::new();
    walk(path, path, &mut entries)?;
    entries.sort();
    Ok(Fingerprint(entries))
}

// Links are recorded, never followed.
fn walk(root: &Path, path: &Path, entries: &mut Vec<(String, u64, u128)>) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            walk(root, &entry?.path(), entries)?;
        }
        return Ok(());
    }
    let relative = path.strip_prefix(root).unwrap_or(path);
    let modified = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    entries.push((
        relative.to_string_lossy().into_owned(),
        meta.len(),
        modified,
    ));
    Ok(())
}

fn lowercase(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Splits into (recycle, kept). A path that no longer exists is in neither.
pub fn plan(created: &[Created], sources: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let sources: Vec<PathBuf> = sources.iter().map(|s| lowercase(s)).collect();
    let mut recycle = Vec::new();
    let mut kept = Vec::new();
    for Created { path, print } in created {
        let current = fingerprint(path);
        if matches!(&current, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            continue;
        }
        let lower = lowercase(path);
        // `starts_with` compares whole components: true for the source itself and any parent.
        let holds_source = sources.iter().any(|s| s.starts_with(&lower));
        if path.is_absolute() && !holds_source && current.is_ok_and(|c| c == *print) {
            recycle.push(path.clone());
        } else {
            kept.push(path.clone());
        }
    }
    (recycle, kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(path: &Path) -> Created {
        Created {
            path: path.to_path_buf(),
            print: fingerprint(path).expect("fingerprint"),
        }
    }

    fn file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "one").expect("write");
        path
    }

    #[test]
    fn unchanged_is_recycled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = file(dir.path(), "a");
        assert_eq!(plan(&[made(&path)], &[]), (vec![path], vec![]));
    }

    #[test]
    fn edited_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = file(dir.path(), "a");
        let created = made(&path);
        fs::write(&path, "longer").expect("write");
        assert_eq!(plan(&[created], &[]), (vec![], vec![path]));
    }

    #[test]
    fn missing_is_in_neither() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = file(dir.path(), "a");
        let created = made(&path);
        fs::remove_file(&path).expect("remove");
        assert_eq!(plan(&[created], &[]), (vec![], vec![]));
    }

    #[test]
    fn a_source_or_its_parent_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = file(dir.path(), "a");
        let upper = PathBuf::from(path.to_string_lossy().to_uppercase());
        assert_eq!(plan(&[made(&path)], &[upper]), (vec![], vec![path.clone()]));
        let folder = dir.path().to_path_buf();
        assert_eq!(plan(&[made(&folder)], &[path]), (vec![], vec![folder]));
    }

    #[test]
    fn folder_with_an_added_file_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("out");
        fs::create_dir(&folder).expect("mkdir");
        file(&folder, "a");
        let created = made(&folder);
        file(&folder, "b");
        assert_eq!(plan(&[created], &[]), (vec![], vec![folder]));
    }
}
