//! Writes `tracing` events to `<dir>\logs\whirl.log`. Without a usable file it runs unlogged.

use std::fmt::{Debug, Write as _};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};
use windows::Win32::System::SystemInformation::GetSystemTime;

const LIMIT: u64 = 1024 * 1024;

pub fn init(dir: &Path) {
    if let Some(file) = open(dir, LIMIT) {
        // Fails only when a logger is set already.
        let _ = tracing::subscriber::set_global_default(Log(Mutex::new(file)));
    }
}

/// The log, moved to `whirl.old.log` first when it has grown past `limit` bytes.
fn open(dir: &Path, limit: u64) -> Option<File> {
    let dir = dir.join("logs");
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join("whirl.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > limit) {
        // A failed rotation only means the log keeps growing until the next start.
        let _ = fs::rename(&path, dir.join("whirl.old.log"));
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

struct Log(Mutex<File>);

#[derive(Default)]
struct Line {
    message: String,
    fields: String,
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        // Writing to a String cannot fail.
        let _ = match field.name() {
            "message" => write!(self.message, "{value:?}"),
            name => write!(self.fields, " {name}={value:?}"),
        };
    }
}

fn now() -> String {
    // SAFETY: no arguments; the time is returned by value.
    let t = unsafe { GetSystemTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

impl Subscriber for Log {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= Level::INFO
    }

    fn event(&self, event: &Event<'_>) {
        let mut line = Line::default();
        event.record(&mut line);
        let meta = event.metadata();
        let mut file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // A log line that cannot be written has nowhere to be reported.
        let _ = writeln!(
            file,
            "{} {:>5} {}: {}{}",
            now(),
            meta.level(),
            meta.target(),
            line.message,
            line.fields
        );
    }

    // Whirl uses no spans.
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_written_and_a_big_log_moves_aside() {
        let dir = std::env::temp_dir().join(format!("whirl-log-{}", std::process::id()));
        let logs = dir.join("logs");
        fs::create_dir_all(&logs).expect("dir");
        fs::write(logs.join("whirl.log"), "0123456789").expect("write");
        let file = open(&dir, 5).expect("open");
        tracing::subscriber::with_default(Log(Mutex::new(file)), || {
            tracing::info!("open mode={}", "hotkey");
            tracing::warn!(files = 2, "drag");
            tracing::debug!("not kept");
        });
        let old = fs::read_to_string(logs.join("whirl.old.log")).expect("old");
        assert_eq!(old, "0123456789");
        let text = fs::read_to_string(logs.join("whirl.log")).expect("new");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].contains("  INFO ") && lines[0].ends_with(": open mode=hotkey"));
        assert!(lines[1].contains("  WARN ") && lines[1].ends_with(": drag files=2"));
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
