//! What the desktop says about itself in files and by `xdg-mime`: the person's folders, the
//! programs installed and which of them opens what.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// An installed program, as its `.desktop` file names it.
#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    pub exec: Vec<String>,
    /// The names its windows and process may carry, in lower case.
    pub names: Vec<String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
}

/// The folder `user-dirs.dirs` names as `key`, else `fallback` in the home folder.
pub fn user_dir(key: &str, fallback: &str) -> Option<PathBuf> {
    let home = home()?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
        .unwrap_or_else(|| home.join(".config"));
    let dirs = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let prefix = format!("XDG_{key}_DIR=");
    let named = dirs
        .lines()
        .find_map(|line| line.trim().strip_prefix(prefix.as_str()))
        .map(|value| value.trim_matches('"'))
        .map(|value| match value.strip_prefix("$HOME/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(value),
        })
        .filter(|path| path.has_root());
    Some(named.unwrap_or_else(|| home.join(fallback)))
}

/// The words of an `Exec` line, without the field codes.
fn words(exec: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => word.extend(chars.next()),
            '%' => {
                if chars.next() == Some('%') {
                    word.push('%');
                }
            }
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    all.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        all.push(word);
    }
    all
}

/// The name a program's file has, in lower case.
pub fn file_name(path: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?;
    Some(name.to_lowercase())
}

/// Reads the main group of the `.desktop` file `text`, whose name is `id`.
fn parse(id: &str, text: &str) -> Entry {
    let mut entry = Entry::default();
    let mut main = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
        } else if let Some(exec) = line.strip_prefix("Exec=").filter(|_| main) {
            entry.exec = words(exec);
        } else if let Some(class) = line.strip_prefix("StartupWMClass=").filter(|_| main) {
            entry.names.push(class.to_lowercase());
        }
    }
    let stem = id.strip_suffix(".desktop").unwrap_or(id).to_lowercase();
    if let Some(last) = stem.rsplit('.').next() {
        entry.names.push(last.to_owned());
    }
    entry.names.push(stem);
    // A starter's own name says nothing about the window that follows.
    let program = entry.exec.first().and_then(|word| file_name(word));
    let starters = ["env", "sh", "bash", "flatpak", "snap"];
    entry
        .names
        .extend(program.filter(|name| !starters.contains(&name.as_str())));
    entry
}

fn entry(id: &str) -> Option<Entry> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
        .or_else(|| Some(home()?.join(".local/share")));
    let shared = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let text = data
        .into_iter()
        .chain(shared.split(':').map(PathBuf::from))
        .find_map(|dir| fs::read_to_string(dir.join("applications").join(id)).ok())?;
    Some(parse(id, &text)).filter(|entry| !entry.exec.is_empty())
}

fn xdg_mime(arguments: &[&std::ffi::OsStr]) -> Option<String> {
    let output = Command::new("xdg-mime")
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let line = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    Some(line).filter(|line| !line.is_empty())
}

/// The program that opens things of the type `mime`.
pub fn handler(mime: &str) -> Option<Entry> {
    let id = xdg_mime(&["query".as_ref(), "default".as_ref(), mime.as_ref()])?;
    entry(&id)
}

/// The program that opens `path`.
pub fn handler_of(path: &Path) -> Option<Entry> {
    let mime = if path.is_dir() {
        "inode/directory".to_owned()
    } else {
        xdg_mime(&["query".as_ref(), "filetype".as_ref(), path.as_ref()])?
    };
    handler(&mime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_file_gives_the_command_and_the_names() {
        let text = "[Desktop Entry]\nExec=\"/opt/My App/run\" --new %U\nStartupWMClass=MyApp\n\
                    [Desktop Action x]\nExec=other\n";
        let entry = parse("org.example.Viewer.desktop", text);
        assert_eq!(entry.exec, ["/opt/My App/run", "--new"]);
        assert_eq!(
            entry.names,
            ["myapp", "viewer", "org.example.viewer", "run"]
        );
        assert_eq!(words("a 100%% %f"), ["a", "100%"]);
    }
}
