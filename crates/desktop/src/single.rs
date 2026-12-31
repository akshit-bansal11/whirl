//! What a second start says to the running copy. It listens on a socket that only its
//! user can write to, and takes one known word a connection, nothing else. Unix only.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{FileTypeExt as _, PermissionsExt as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// What a second start asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Settings,
    /// The shortcut was pressed.
    Open,
    /// It was let go.
    Release,
}

const WORDS: [(Word, &[u8]); 3] = [
    (Word::Settings, b"settings"),
    (Word::Open, b"open"),
    (Word::Release, b"release"),
];
/// Longer than any word, so that a longer text is not cut into one.
const LIMIT: u64 = 16;
const WAIT: Duration = Duration::from_secs(1);

/// The socket: in the session's run folder (`XDG_RUNTIME_DIR`), else in the data folder.
pub fn path(runtime: Option<OsString>, data: &Path) -> PathBuf {
    let runtime = runtime.map(PathBuf::from).filter(|dir| dir.has_root());
    runtime
        .unwrap_or_else(|| data.to_owned())
        .join("whirl.sock")
}

/// Calls `said` for each known word that arrives. Only for the holder of the one-copy lock: a
/// socket left by a crash is removed, and nothing that is not a socket.
pub fn listen(path: &Path, said: impl Fn(Word) + Send + 'static) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
        fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    // Connecting needs the right to write, so this keeps every other user out.
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            if let Some(word) = heard(stream) {
                said(word);
            }
        }
    });
    Ok(())
}

fn heard(stream: UnixStream) -> Option<Word> {
    let mut said = Vec::new();
    // macOS refuses the limit on a socket whose other end has closed already; what that one
    // sent is all there, so the read cannot wait.
    let _ = stream.set_read_timeout(Some(WAIT));
    stream.take(LIMIT).read_to_end(&mut said).ok()?;
    WORDS
        .iter()
        .find(|(_, text)| said == *text)
        .map(|(word, _)| *word)
}

/// Says `word` to the running copy.
pub fn ask(path: &Path, word: Word) -> io::Result<()> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_write_timeout(Some(WAIT))?;
    let text = WORDS.iter().find(|(known, _)| *known == word);
    stream.write_all(text.map_or(&[], |(_, text)| text))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn only_the_known_words_arrive_and_a_left_socket_does_not_block() {
        let dir = std::env::temp_dir().join(format!("whirl-sock-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("folder");
        let socket = path(None, &dir);
        assert_eq!(path(Some("run".into()), &dir), socket);
        assert_eq!(
            path(Some("/run/u".into()), &dir),
            Path::new("/run/u/whirl.sock")
        );
        // What a crash leaves behind.
        drop(UnixListener::bind(&socket).expect("first"));
        let (send, heard) = mpsc::channel();
        listen(&socket, move |word| send.send(word).expect("told")).expect("listens");
        let mode = fs::metadata(&socket).expect("socket").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        for junk in [
            "settingsx",
            "quit",
            "",
            "opens",
            "open\n",
            "releasereleaserelease",
        ] {
            let mut stream = UnixStream::connect(&socket).expect("connects");
            stream.write_all(junk.as_bytes()).expect("writes");
        }
        for word in [Word::Settings, Word::Open, Word::Release] {
            ask(&socket, word).expect("asks");
        }
        for word in [Word::Settings, Word::Open, Word::Release] {
            assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok(word));
        }
        assert!(heard.try_recv().is_err());
        // A file of someone's is left alone.
        let other = dir.join("notes");
        fs::write(&other, "x").expect("file");
        assert!(listen(&other, |_| {}).is_err());
        assert_eq!(fs::read(&other).expect("still there"), b"x");
        let _ = fs::remove_dir_all(&dir);
    }
}
