//! Running Filee's command line. Filee only ever writes into a new staging folder; the results
//! are then moved next to the originals without replacing anything. Nothing here logs a path.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use whirl_core::convert::{ConvertOp, FormatInfo, Report, ReportFile, args, parse_progress};
use whirl_core::undo::{Created, fingerprint};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_ProgramFiles};
use windows::core::HSTRING;

use crate::shell::{known_folder, move_new, system_command};

const CLI: &str = "filee-cli.exe";
const UNINSTALL: &str =
    r"Microsoft\Windows\CurrentVersion\Uninstall\{C8686E06-8327-40A2-B0F7-3DEDD61D9248}_is1";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STAGING_PREFIX: &str = ".whirl-tmp-";
const CANCELLED: &str = "Conversion cancelled";

/// What one whole conversion left behind.
pub struct Outcome {
    pub report: Report,
    /// Every new file or folder, for undo.
    pub created: Vec<Created>,
    /// Set when a staging folder could not be emptied.
    pub leftover: Option<String>,
}

fn registry_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (subkey, value) = (HSTRING::from(subkey), HSTRING::from(value));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the names are NUL-terminated and `buffer` is writable for `size` bytes.
    let code = unsafe {
        RegGetValueW(
            root,
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if code.is_err() {
        return None;
    }
    let length = buffer.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// The version the installer recorded, if it did.
pub fn installed_version() -> Option<String> {
    [
        (HKEY_CURRENT_USER, format!(r"Software\{UNINSTALL}")),
        (HKEY_LOCAL_MACHINE, format!(r"Software\{UNINSTALL}")),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"Software\WOW6432Node\{UNINSTALL}"),
        ),
    ]
    .into_iter()
    .find_map(|(root, key)| registry_string(root, &key, "DisplayVersion"))
}

/// The installed CLI: the usual folders, then the installer's registry entry, then PATH.
pub fn find() -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(cli) = std::env::var_os("WHIRL_FILEE_CLI") {
        // Pointing it at nothing hides Filee.
        return Some(PathBuf::from(cli)).filter(|cli| cli.is_file());
    }
    let folder = |id, rest: &str| known_folder(id).map(|base| base.join(rest));
    let usual = [
        folder(&FOLDERID_ProgramFiles, "Filee"),
        folder(&FOLDERID_LocalAppData, r"Programs\Filee"),
    ];
    let registered = [
        (HKEY_CURRENT_USER, format!(r"Software\{UNINSTALL}")),
        (HKEY_LOCAL_MACHINE, format!(r"Software\{UNINSTALL}")),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"Software\WOW6432Node\{UNINSTALL}"),
        ),
    ]
    .into_iter()
    .filter_map(|(root, key)| registry_string(root, &key, "InstallLocation"))
    .map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let own = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let excluded: Vec<PathBuf> = own.into_iter().chain(std::env::current_dir()).collect();
    first_cli(usual.into_iter().flatten().chain(registered), &[])
        .or_else(|| first_cli(std::env::split_paths(&path), &excluded))
}

/// The CLI in the first of `dirs` that has it. An empty or relative entry would run whatever sits
/// in the current folder, and so would the folders in `excluded`.
fn first_cli(dirs: impl Iterator<Item = PathBuf>, excluded: &[PathBuf]) -> Option<PathBuf> {
    let excluded: Vec<PathBuf> = excluded
        .iter()
        .filter_map(|dir| fs::canonicalize(dir).ok())
        .collect();
    dirs.filter(|dir| dir.is_absolute())
        .filter(|dir| fs::canonicalize(dir).is_ok_and(|real| !excluded.contains(&real)))
        .map(|dir| dir.join(CLI))
        .find(|cli| cli.is_file())
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

/// What Filee can make from files with this extension.
pub fn formats(cli: &Path, ext: &str) -> Result<FormatInfo, String> {
    static CACHE: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    let parse = |json: &str| {
        serde_json::from_str::<FormatInfo>(json).map_err(|_| "No shared format".to_string())
    };
    let cached = CACHE.lock().ok().and_then(|cache| cache.get(ext).cloned());
    if let Some(json) = cached {
        return parse(&json);
    }
    let output = command(cli)
        .args(["formats", ext, "--json"])
        .output()
        .map_err(|_| "Could not start Filee".to_string())?;
    let json = String::from_utf8_lossy(&output.stdout).into_owned();
    let info = parse(&json)?;
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(ext.to_string(), json);
    }
    Ok(info)
}

/// Ends a running conversion, with the engine processes it started.
pub fn cancel(pid: u32) {
    let Some(mut taskkill) = system_command("taskkill.exe") else {
        return;
    };
    // A failure means the process has already ended.
    let _ = taskkill
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn failure(op: &ConvertOp, stdout: &str, last_line: Option<String>) -> String {
    let unknown_preset = serde_json::from_str::<serde_json::Value>(stdout)
        .is_ok_and(|v| v["errorKey"] == "cli.unknown_preset");
    match op {
        ConvertOp::Preset { id, .. } if unknown_preset => {
            format!("Filee no longer has the preset this needs ({id})")
        }
        _ => last_line.unwrap_or_else(|| "Filee stopped without a result".to_string()),
    }
}

/// One run of the CLI into `staging`. Setting `cancelled` ends the process.
/// `on_fraction` gets the progress over all of `files`.
pub fn convert(
    cli: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    staging: &Path,
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Result<Report, String> {
    let mut child = command(cli)
        .args(args(op, files, staging))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start Filee".to_string())?;

    // Both pipes are drained on their own threads, so neither can fill up and stall Filee.
    let stdout = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut text = String::new();
            // A broken pipe leaves text that does not parse, which is reported as a failure.
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });
    let (send, lines) = mpsc::channel::<String>();
    let stderr = child.stderr.take().map(|pipe| {
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        })
    });

    let mut latest: HashMap<String, f64> = HashMap::new();
    let mut last_line = None;
    let mut read = |line: String| {
        if let Some((source, fraction)) = parse_progress(&line) {
            latest.insert(source, fraction);
            on_fraction(latest.values().sum::<f64>() / files.len().max(1) as f64);
        } else if !line.trim().is_empty() && !line.starts_with('{') {
            last_line = Some(line);
        }
    };
    let mut killed = false;
    while matches!(child.try_wait(), Ok(None)) {
        if !killed && cancelled.load(Ordering::SeqCst) {
            cancel(child.id());
            killed = true;
        }
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(50)) {
            read(line);
        } else {
            // Also reached at once when stderr is closed, so this never spins.
            thread::sleep(Duration::from_millis(10));
        }
    }
    if let Some(thread) = stderr {
        // A reader that panicked has nothing left to give.
        let _ = thread.join();
    }
    lines.try_iter().for_each(&mut read);
    let stdout = stdout.and_then(|t| t.join().ok()).unwrap_or_default();

    serde_json::from_str(stdout.trim()).map_err(|_| failure(op, &stdout, last_line))
}

/// merge-pdf is one group, saved beside the first file by name. Otherwise one per folder.
fn groups(op: &ConvertOp, files: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let parent = |file: &Path| file.parent().map(Path::to_path_buf).unwrap_or_default();
    if matches!(op, ConvertOp::Preset { id, .. } if id == "merge-pdf") {
        let first = files
            .iter()
            .min_by_key(|f| f.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        return first
            .map(|f| (parent(f), files.to_vec()))
            .into_iter()
            .collect();
    }
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for file in files {
        let folder = parent(file);
        match groups.iter_mut().find(|(dir, _)| *dir == folder) {
            Some((_, group)) => group.push(file.clone()),
            None => groups.push((folder, vec![file.clone()])),
        }
    }
    groups
}

fn create_staging(dest: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let staging = dest.join(format!("{STAGING_PREFIX}{}-{n}", std::process::id()));
    // `create_dir` fails on an existing folder, so the folder is always this run's own.
    fs::create_dir(&staging).map_err(|_| "Can't write next to the files".to_string())?;
    Ok(staging)
}

/// Moves every result out of the staging folder and records it.
fn move_results(staging: &Path, dest: &Path, created: &mut Vec<Created>) {
    let Ok(entries) = fs::read_dir(staging) else {
        return;
    };
    let entries: Vec<_> = entries.filter_map(Result::ok).collect();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        // A file that cannot be moved stays in the staging folder, which is then reported.
        if let Ok(path) = move_new(&entry.path(), dest, &name) {
            // Without a fingerprint undo leaves the file alone.
            if let Ok(print) = fingerprint(&path) {
                created.push(Created { path, print });
            }
        }
    }
}

fn add(total: &mut Report, report: Report) {
    total.converted += report.converted;
    total.skipped += report.skipped;
    total.failed += report.failed;
    total.files.extend(report.files);
}

fn failed(files: &[PathBuf], error: &str) -> Report {
    Report {
        converted: 0,
        skipped: 0,
        failed: u32::try_from(files.len()).unwrap_or(u32::MAX),
        files: files
            .iter()
            .map(|file| ReportFile {
                source: file.to_string_lossy().into_owned(),
                state: "failed".to_string(),
                outputs: Vec::new(),
                error: Some(error.to_string()),
                error_key: None,
                needs_engines: Vec::new(),
            })
            .collect(),
    }
}

/// One whole conversion, group by group. Groups finished before a cancel are kept.
pub fn run_conversion(
    cli: &Path,
    op: &ConvertOp,
    files: &[PathBuf],
    cancelled: &AtomicBool,
    on_fraction: &mut dyn FnMut(f64),
) -> Outcome {
    let mut outcome = Outcome {
        report: failed(&[], ""),
        created: Vec::new(),
        leftover: None,
    };
    let total = files.len().max(1) as f64;
    let mut done = 0;
    for (dest, group) in groups(op, files) {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let staging = match create_staging(&dest) {
            Ok(staging) => staging,
            Err(error) => {
                add(&mut outcome.report, failed(&group, &error));
                done += group.len();
                continue;
            }
        };
        let share = group.len() as f64 / total;
        let before = done as f64 / total;
        let result = convert(cli, op, &group, &staging, cancelled, &mut |fraction| {
            on_fraction(before + share * fraction);
        });
        done += group.len();
        // A failed removal is found by the `exists` check below.
        let _ = match result {
            Ok(report) => {
                add(&mut outcome.report, report);
                move_results(&staging, &dest, &mut outcome.created);
                fs::remove_dir(&staging)
            }
            Err(error) => {
                let error = if cancelled.load(Ordering::SeqCst) {
                    CANCELLED
                } else {
                    &error
                };
                add(&mut outcome.report, failed(&group, error));
                fs::remove_dir_all(&staging)
            }
        };
        if staging.exists() {
            let name = staging.file_name().unwrap_or_default().to_string_lossy();
            outcome.leftover = Some(format!("Some files are still in {name}"));
        }
    }
    outcome
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A temp folder that is removed with its contents.
    pub(crate) struct Temp(PathBuf);

    impl Temp {
        pub(crate) fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("whirl-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).expect("temp dir");
            Self(dir)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }

        pub(crate) fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).expect("write");
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            // Left for the runner to clear if something still holds it.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn path_never_finds_the_current_or_own_folder() {
        let own = Temp::new("own");
        own.file(CLI, b"planted");
        let dirs = || {
            ["", ".", "relative"]
                .into_iter()
                .map(PathBuf::from)
                .chain([own.path().to_path_buf()])
        };
        assert_eq!(first_cli(dirs(), &[own.path().to_path_buf()]), None);
        assert_eq!(first_cli(dirs(), &[]), Some(own.path().join(CLI)));
    }

    fn to_jpg() -> ConvertOp {
        ConvertOp::To {
            format: "jpg".to_string(),
            quality: None,
        }
    }

    fn no_staging(dir: &Path) -> bool {
        fs::read_dir(dir).expect("read_dir").all(|entry| {
            let name = entry.expect("entry").file_name();
            !name.to_string_lossy().starts_with(STAGING_PREFIX)
        })
    }

    /// A stand-in CLI. The seventh argument of a `--to` run is the output folder.
    fn fake(dir: &Temp, script: &str) -> PathBuf {
        dir.file("fake.cmd", format!("@echo off\r\n{script}\r\n").as_bytes())
    }

    fn run(dir: &Temp, cli: &Path, cancelled: &AtomicBool) -> Outcome {
        let source = dir.file("a.png", b"source");
        let outcome = run_conversion(
            cli,
            &to_jpg(),
            std::slice::from_ref(&source),
            cancelled,
            &mut |_| {},
        );
        assert_eq!(fs::read(source).expect("read"), b"source");
        assert!(no_staging(dir.path()));
        assert_eq!(outcome.leftover, None);
        outcome
    }

    #[test]
    fn staging_is_gone_after_success() {
        let dir = Temp::new("success");
        dir.file("a.jpg", b"older");
        let cli = fake(
            &dir,
            "echo new> \"%~7\\a.jpg\"\r\necho {\"converted\":1,\"skipped\":0,\"failed\":0,\"files\":[]}",
        );
        let outcome = run(&dir, &cli, &AtomicBool::new(false));
        assert_eq!(outcome.report.converted, 1);
        assert_eq!(outcome.created.len(), 1);
        assert_eq!(outcome.created[0].path, dir.path().join("a (2).jpg"));
        assert_eq!(fs::read(dir.path().join("a.jpg")).expect("read"), b"older");
    }

    #[test]
    fn staging_is_gone_after_failure() {
        let dir = Temp::new("failure");
        let cli = fake(
            &dir,
            "echo part> \"%~7\\a.jpg\"\r\necho broke 1>&2\r\nexit /b 1",
        );
        let outcome = run(&dir, &cli, &AtomicBool::new(false));
        assert_eq!(outcome.report.failed, 1);
        assert_eq!(outcome.report.files[0].error.as_deref(), Some("broke "));
        assert!(outcome.created.is_empty());
    }

    #[test]
    fn staging_is_gone_after_cancel() {
        let dir = Temp::new("cancel");
        let cli = fake(
            &dir,
            "echo part> \"%~7\\a.jpg\"\r\nping -n 60 127.0.0.1 >nul",
        );
        let cancelled = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_secs(2));
                cancelled.store(true, Ordering::SeqCst);
            });
            run(&dir, &cli, &cancelled)
        });
        assert_eq!(outcome.report.files[0].error.as_deref(), Some(CANCELLED));
        assert!(outcome.created.is_empty());
    }

    /// Run by the filee-contract workflow, where Filee is installed.
    #[test]
    #[ignore = "needs Filee and WHIRL_REAL_DIR holding a.png and b.png"]
    fn real_filee() {
        let dir = PathBuf::from(std::env::var_os("WHIRL_REAL_DIR").expect("WHIRL_REAL_DIR"));
        let cli = find().expect("Filee is installed");
        let files = [dir.join("a.png"), dir.join("b.png")];
        let before = files.each_ref().map(|f| fs::read(f).expect("read"));
        let taken = dir.join("a.jpg");
        fs::write(&taken, b"not mine").expect("write");
        let go = AtomicBool::new(false);
        assert!(formats(&cli, "png").expect("formats").targets.len() > 1);

        let jpg = run_conversion(&cli, &to_jpg(), &files[..1], &go, &mut |_| {});
        assert_eq!(jpg.created.len(), 1);
        assert_eq!(jpg.created[0].path, dir.join("a (2).jpg"));
        assert_eq!(fs::read(&taken).expect("read"), b"not mine");
        println!("never overwrite: a.jpg unchanged, result saved as a (2).jpg");

        let merge = ConvertOp::Preset {
            id: "merge-pdf".to_string(),
            sort_name: true,
        };
        let pdf = run_conversion(&cli, &merge, &files, &go, &mut |_| {});
        assert_eq!(pdf.report.converted, 2);
        assert_eq!(pdf.created.len(), 1);
        assert_eq!(pdf.created[0].path, dir.join("a_merged.pdf"));

        assert_eq!(files.each_ref().map(|f| fs::read(f).expect("read")), before);
        assert!(no_staging(&dir));
        assert_eq!((jpg.leftover, pdf.leftover), (None, None));
    }
}
