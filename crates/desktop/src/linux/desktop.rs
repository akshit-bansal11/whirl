//! What the desktop says about itself in files and by `xdg-mime`: the person's folders, the
//! programs installed and which of them opens what.

use std::fs;
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// An installed program, as its `.desktop` file names it.
#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    pub exec: Vec<String>,
    /// It asks to run in a terminal.
    pub terminal: bool,
    pub directory: Option<PathBuf>,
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
    let config = config_home()?;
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

/// The most of a `.desktop` file that is read, and the most words of its command.
const MAX_FILE: u64 = 256 << 10;
const MAX_WORDS: usize = 256;

/// The text of a file, unless it is not a plain one or larger than any `.desktop` file.
pub fn text(path: &Path) -> Option<String> {
    // Asked first: opening a pipe would wait for its writer.
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = fs::File::open(path).ok()?;
    file.take(MAX_FILE + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MAX_FILE).then_some(text)
}

/// The value of `key` in the main group, as it is written.
pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut main = false;
    text.lines().map(str::trim).find_map(|line| {
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
            return None;
        }
        let (name, value) = line.split_once('=').filter(|_| main)?;
        (name.trim_end() == key).then(|| value.trim_start())
    })
}

/// The escapes every text value may have.
pub fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            other => {
                out.push('\\');
                out.extend(other);
            }
        }
    }
    out
}

/// The words of an `Exec` line by the standard's quoting, without the field codes. No shell
/// reads them. `None` for a quote that does not end or words without end.
fn words(exec: &str) -> Option<Vec<String>> {
    let mut all = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => {
                let next = chars.next()?;
                let word = word.get_or_insert_default();
                if !"\"`$\\".contains(next) {
                    word.push('\\');
                }
                word.push(next);
            }
            '%' => {
                if chars.next() == Some('%') {
                    word.get_or_insert_default().push('%');
                }
            }
            c if c.is_whitespace() && !quoted => all.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    (!quoted && all.len() <= MAX_WORDS).then_some(all)
}

/// The name a program's file has, in lower case.
pub fn file_name(path: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?;
    Some(name.to_lowercase())
}

/// Whether `program`, a path or a name of `PATH`, is there to be run.
pub fn found(program: &str) -> bool {
    let runs = |path: PathBuf| {
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return runs(PathBuf::from(program));
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths).any(|dir| runs(dir.join(program)))
}

/// Reads the main group of the `.desktop` file `text`, whose name is `id`.
fn parse(id: &str, text: &str) -> Entry {
    let mut entry = Entry {
        exec: value(text, "Exec")
            .and_then(|exec| words(&unescape(exec)))
            .unwrap_or_default(),
        terminal: value(text, "Terminal") == Some("true"),
        directory: value(text, "Path")
            .map(|path| PathBuf::from(unescape(path)))
            .filter(|path| path.has_root()),
        names: Vec::new(),
    };
    if let Some(class) = value(text, "StartupWMClass") {
        entry.names.push(unescape(class).to_lowercase());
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

/// The program a `.desktop` file starts: an application that is not marked as removed, whose
/// `TryExec` is there and whose command can be read.
#[cfg(any(test, feature = "e2e"))]
pub fn launchable(text: &str) -> Option<Entry> {
    runnable("", text)
}

fn runnable(id: &str, text: &str) -> Option<Entry> {
    if value(text, "Type").is_some_and(|kind| kind != "Application")
        || value(text, "Hidden") == Some("true")
        || value(text, "TryExec").is_some_and(|program| !found(&unescape(program)))
    {
        return None;
    }
    Some(parse(id, text)).filter(|entry| entry.exec.first().is_some_and(|p| !p.is_empty()))
}

/// The program of the `.desktop` file at `path`.
pub fn from_file(path: &Path) -> Option<Entry> {
    let id = path.file_name()?.to_str()?;
    runnable(id, &text(path)?)
}

/// `$XDG_CONFIG_HOME`, else `.config` in the home folder.
pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
        .or_else(|| Some(home()?.join(".config")))
}

/// The folders of `.desktop` files and the like, the person's own first.
pub fn data_dirs() -> Vec<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.has_root())
        .or_else(|| Some(home()?.join(".local/share")));
    let shared = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let shared = shared.split(':').map(PathBuf::from);
    data.into_iter()
        .chain(shared.filter(|path| path.has_root()))
        .collect()
}

fn entry(id: &str) -> Option<Entry> {
    // The first folder that has the name decides, also when it says no.
    let path = data_dirs()
        .into_iter()
        .map(|dir| dir.join("applications").join(id))
        .find(|path| path.exists())?;
    from_file(&path)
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
        assert_eq!(words("a 100%% %f").expect("words"), ["a", "100%"]);
        // Quoting keeps what a shell would take apart in one word, and no shell sees it.
        assert_eq!(
            words(r#"p "a; rm \"x\" \$y" ""  %U"#).expect("words"),
            ["p", r#"a; rm "x" $y"#, ""]
        );
        assert_eq!(words("p \"open"), None);
        assert_eq!(words(&"a ".repeat(MAX_WORDS + 1)), None);
        let gone = "[Desktop Entry]\nExec=true\nHidden=true\n";
        assert_eq!(launchable(gone), None);
        let term = launchable("[Desktop Entry]\nExec=true\nTerminal=true\n");
        assert!(term.is_some_and(|entry| entry.terminal));
    }
}
