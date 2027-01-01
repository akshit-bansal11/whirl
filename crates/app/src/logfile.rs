//! Writes `tracing` events to `<dir>/logs/whirl.log`. Without a usable file it runs unlogged.

use std::fmt::{Debug, Write as _};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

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
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    // The log may name the user's files: nobody else reads it, nor one an older build left.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        options.mode(0o600);
        for file in [&path, &dir.join("whirl.old.log")] {
            let _ = fs::set_permissions(file, fs::Permissions::from_mode(0o600));
        }
    }
    options.open(path).ok()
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
    // A clock set before 1970 is logged as 1970.
    stamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

/// The UTC time that long after 1970-01-01, as `2024-02-29T12:00:00.000Z`.
fn stamp(since: Duration) -> String {
    let seconds = since.as_secs();
    let (year, month, day) = date(seconds / 86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        since.subsec_millis()
    )
}

/// Year, month and day of the day that many days after 1970-01-01.
fn date(days: u64) -> (u64, u64, u64) {
    // Howard Hinnant's `civil_from_days`: years are counted from 1 March, in eras of 400.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, day)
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

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_the_log() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("whirl-logmode-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log = dir.join("logs").join("whirl.log");
        let mode = || fs::metadata(&log).expect("log").permissions().mode() & 0o777;
        drop(open(&dir, LIMIT).expect("new"));
        assert_eq!(mode(), 0o600);
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).expect("mode");
        drop(open(&dir, LIMIT).expect("again"));
        assert_eq!(mode(), 0o600);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn times_are_utc_dates() {
        let at = |millis| stamp(Duration::from_millis(millis));
        assert_eq!(at(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(at(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(at(1_709_209_845_007), "2024-02-29T12:30:45.007Z");
        assert_eq!(at(1_709_251_200_000), "2024-03-01T00:00:00.000Z");
        assert_eq!(at(1_735_689_599_999), "2024-12-31T23:59:59.999Z");
        assert_eq!(at(1_735_689_600_000), "2025-01-01T00:00:00.000Z");
    }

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
