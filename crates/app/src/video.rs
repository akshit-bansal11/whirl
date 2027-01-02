//! Running yt-dlp for a dragged link, and `whirl-media` on what it fetched. Both run
//! in a job, so that their children die with them, without a shell, and write only into folders
//! made for the run. Nothing here logs an address, a title or a path.

use std::ffi::OsString;
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use whirl_core::links::{
    self, FAILED, FETCHED, Listing, MOST_JSON, Output, Plan, Progress, fetch_args, file_name,
    list_args, media_args,
};
use whirl_core::undo::{Created, fingerprint};

#[cfg(unix)]
use whirl_core::addons::{VIDEO, folder, here, present};

#[cfg(unix)]
use crate::addons;
use crate::addons::Held;
use crate::converter::{self, Files, Outcome, Processes, Stall};

/// The longest the question what a link offers may take.
const ASK_LIMIT: Duration = Duration::from_secs(60);
/// The longest a run may say nothing. There is no limit on the whole download.
pub const SILENT: Duration = Duration::from_secs(120);
/// The start of the name of a folder made to ask in.
const ASKED: &str = "whirl-ask-";
/// How many taken names are passed over.
const TRIES: u32 = 100;
const NO_FOLDER: &str = "Could not make a temporary folder";
const NO_ANSWER: &str = "The site did not answer in time";
pub const STOPPED: &str = "The download stopped responding";
pub const CANCELLED: &str = "Download cancelled";
const NOT_MADE: &str = "The downloaded file could not be converted";
const NO_SUBTITLES: &str = "The site has no subtitles that can be saved as SRT";
const NOT_STARTED: &str =
    "The download tools did not start. Remove them in Settings and download them again";

/// The programs of a run. While it lives the add-on is not updated or removed.
pub struct Tools {
    pub ytdlp: PathBuf,
    pub qjs: PathBuf,
    pub media: PathBuf,
    pub silent: Duration,
    pub held: Option<Held>,
}

pub enum Unready {
    /// The add-on is not downloaded.
    Missing,
    Why(String),
}

/// An add-on of this system checked and held: see `addons::hold`. It reads files, so not for the
/// main thread.
#[cfg(unix)]
pub fn hold_here(system: &impl Processes, id: &str) -> Result<Held, String> {
    addons::hold(here(), id, |id| {
        let exe = converter::find().ok_or(converter::MISSING)?;
        let dir = folder().ok_or(addons::NOT_THERE)?;
        addons::installed(system, &exe, &dir, here(), id)
    })
}

/// The tools of a link's download on Linux and macOS, checked and held.
#[cfg(unix)]
pub fn tools_here(system: &impl Processes) -> Result<Tools, Unready> {
    let folder = folder().ok_or(Unready::Missing)?;
    if present(&folder, here(), VIDEO).is_none() {
        return Err(Unready::Missing);
    }
    let held = hold_here(system, VIDEO).map_err(Unready::Why)?;
    let media = converter::find()
        .map(|exe| exe.with_file_name("whirl-media"))
        .filter(|exe| exe.is_file())
        .ok_or_else(|| Unready::Why(converter::MISSING.to_owned()))?;
    Ok(Tools {
        ytdlp: held.dir.join("yt-dlp"),
        qjs: held.dir.join("qjs"),
        media,
        silent: SILENT,
        held: Some(held),
    })
}

/// What a download asks of a system beyond its processes and files.
pub trait Downloader: Processes + Files {
    /// The only folder of programs yt-dlp may search.
    fn programs(&self) -> PathBuf;
    /// Marks a file as downloaded, as a browser does, where the system has such a mark.
    fn mark_downloaded(&self, file: &Path);
}

impl<T: Downloader + ?Sized> Downloader for &T {
    fn programs(&self) -> PathBuf {
        (**self).programs()
    }
    fn mark_downloaded(&self, file: &Path) {
        (**self).mark_downloaded(file);
    }
}

/// Whether a variable of the environment would change what yt-dlp or its Python does.
pub fn changes_the_tool(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    [
        "PYTHON",
        "YTDL",
        "YT_DLP",
        "SSL",
        "REQUESTS_",
        "CURL_",
        "_PYI",
        "_MEI",
        "XDG_",
        "QJS",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// Removes what a quit left of the questions asked before.
pub fn sweep_asks() {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(ASKED) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

struct Ran {
    success: bool,
    errors: String,
}

enum Ended {
    Cancelled,
    TimedOut,
    NotStarted,
}

/// How long a run may take and say nothing, how much it may say, and the file whose growth counts.
struct Limits<'a> {
    whole: Option<Duration>,
    silent: Duration,
    cap: u64,
    watch: Option<&'a Path>,
}

/// Runs `program` in a job with `temp` as its temporary and working folder, and gives each line
/// of its stdout to `on`.
fn run(
    system: &impl Downloader,
    program: &Path,
    args: &[OsString],
    temp: &Path,
    cancelled: &AtomicBool,
    limits: Limits,
    on: &mut dyn FnMut(&str),
) -> Result<Ran, Ended> {
    let Limits {
        whole,
        silent,
        cap,
        watch,
    } = limits;
    let mut command: Command = converter::command(program);
    for (name, _) in std::env::vars_os() {
        if changes_the_tool(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    command
        .args(args)
        .env("TEMP", temp)
        .env("TMP", temp)
        // Never a program of the user's own, such as another ffmpeg.
        .env("PATH", system.programs())
        .env("NoDefaultCurrentDirectoryInExePath", "1")
        .current_dir(temp)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if cfg!(unix) {
        command.env("TMPDIR", temp);
    }
    let mut child = command.spawn().map_err(|_| Ended::NotStarted)?;
    // ponytail: the job holds it a moment after it starts. It unpacks itself for far longer
    // than that before it starts a child of its own.
    let memory = converter::memory_limit(system.physical_memory());
    let Some(job) = system.hold(&child, memory) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Ended::NotStarted);
    };
    let (send, lines) = mpsc::channel::<(bool, String)>();
    let pipes: [(bool, Option<Box<dyn Read + Send>>); 2] = [
        (true, child.stdout.take().map(|p| Box::new(p) as _)),
        (false, child.stderr.take().map(|p| Box::new(p) as _)),
    ];
    for (out, pipe) in pipes {
        let send = send.clone();
        if let Some(pipe) = pipe {
            // Never joined: nothing may make Cancel or Quit wait for a pipe.
            thread::spawn(move || {
                converter::each_line(BufReader::new(pipe.take(cap)), |line| {
                    send.send((out, line)).is_ok()
                });
            });
        }
    }
    drop(send);
    let mut errors = String::new();
    let mut read = |(out, line): (bool, String)| {
        if out {
            on(&line);
        } else if errors.len() < 64 << 10 {
            errors.push_str(&line);
            errors.push('\n');
        }
    };
    let started = Instant::now();
    let mut stall = Stall::new(started);
    let mut written = 0;
    let status = loop {
        if cancelled.load(Ordering::SeqCst) {
            job.end();
            let _ = child.wait();
            return Err(Ended::Cancelled);
        }
        if whole.is_some_and(|limit| started.elapsed() > limit)
            || stall.over(Instant::now(), silent)
        {
            job.end();
            let _ = child.wait();
            return Err(Ended::TimedOut);
        }
        // A program may be busy with its file and say nothing.
        if let Some(size) = watch.and_then(|file| fs::metadata(file).ok())
            && size.len() > written
        {
            written = size.len();
            stall.event(Instant::now());
        }
        match lines.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                stall.event(Instant::now());
                read(line);
            }
            Err(error) => {
                if let Ok(Some(status)) = child.try_wait() {
                    break status;
                }
                if error == mpsc::RecvTimeoutError::Disconnected {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
    };
    // What is still on its way, without waiting for a pipe something else holds.
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(200)) {
        read(line);
    }
    drop(job);
    Ok(Ran {
        success: status.success(),
        errors,
    })
}

/// A folder of its own in the temporary folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Option<Scratch> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let prefix = format!("{ASKED}{}-", std::process::id());
        own_folder(&std::env::temp_dir(), &prefix, &NEXT).map(Scratch)
    }
}

/// A new folder `<parent>/<prefix><n>` for this user alone. Where others can write to `parent`, a
/// name that is there already may be anyone's, so it is passed over and never used.
fn own_folder(parent: &Path, prefix: &str, next: &AtomicU32) -> Option<PathBuf> {
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt as _;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    for _ in 0..TRIES {
        let dir = parent.join(format!("{prefix}{}", next.fetch_add(1, Ordering::Relaxed)));
        match builder.create(&dir) {
            Ok(()) => return Some(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    None
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// Removes a folder of ours. A virus scanner may hold a new file for a moment.
fn remove(folder: &Path) -> bool {
    for _ in 0..20 {
        if fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

/// What the link offers. The error is a sentence for the wheel.
pub fn ask(
    system: &impl Downloader,
    tools: &Tools,
    url: &str,
    cancelled: &AtomicBool,
) -> Result<Listing, String> {
    let scratch = Scratch::new().ok_or(NO_FOLDER)?;
    let mut json = String::new();
    let ran = run(
        system,
        &tools.ytdlp,
        &list_args(&tools.qjs, url),
        &scratch.0,
        cancelled,
        Limits {
            whole: Some(ASK_LIMIT),
            silent: ASK_LIMIT,
            cap: MOST_JSON,
            watch: None,
        },
        &mut |line| json.push_str(line),
    );
    match ran {
        Err(Ended::Cancelled) => Err(CANCELLED.to_owned()),
        Err(Ended::TimedOut) => Err(NO_ANSWER.to_owned()),
        Err(Ended::NotStarted) => Err(NOT_STARTED.to_owned()),
        Ok(ran) if !ran.success => Err(links::message(&ran.errors).to_owned()),
        Ok(_) => links::parse_listing(&json).map_err(str::to_owned),
    }
}

/// The file yt-dlp names, when it really lies in `root`.
fn inside(root: &Path, named: &str) -> Option<PathBuf> {
    let path = fs::canonicalize(named).ok()?;
    (path.is_file() && path.parent() == Some(root)).then_some(path)
}

/// The fetched files a plan needs, in the order of its inputs.
fn fetched(plan: &Plan, staging: &Path, done: &[String]) -> Option<Vec<PathBuf>> {
    let root = fs::canonicalize(staging).ok()?;
    if matches!(plan.output, Output::Subtitles { .. }) {
        let file = fs::read_dir(&root)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let ext = path.extension().unwrap_or_default().to_string_lossy();
                name.starts_with("part.")
                    && ["vtt", "srt", "ass", "ssa"].contains(&ext.as_ref())
                    && path.is_file()
            })?;
        return Some(vec![file]);
    }
    let files: Vec<PathBuf> = done.iter().filter_map(|d| inside(&root, d)).collect();
    plan.video
        .iter()
        .chain(&plan.audio)
        .map(|id| {
            let start = format!("part.{id}.");
            files
                .iter()
                .find(|f| {
                    f.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(&start))
                })
                .cloned()
        })
        .collect()
}

/// Makes the one result from the fetched files, in `staging`.
fn make(
    system: &impl Downloader,
    tools: &Tools,
    plan: &Plan,
    inputs: &[PathBuf],
    staging: &Path,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    let extensions: &[&str] = match &plan.output {
        Output::Video(container) => &[container.extension()],
        Output::Auto => &["mp4", "mkv"],
        Output::Sound(sound, _) => &[sound.extension()],
        Output::Subtitles { .. } => &["srt"],
    };
    let inputs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    let mut said = NOT_MADE;
    for extension in extensions {
        let out = staging.join(format!("result.{extension}"));
        let ran = run(
            system,
            &tools.media,
            &media_args(&plan.output, &inputs, &out),
            &staging.join("tmp"),
            cancelled,
            Limits {
                whole: None,
                silent: tools.silent,
                cap: u64::MAX,
                watch: Some(&out),
            },
            &mut |_| {},
        );
        match ran {
            Err(Ended::Cancelled) => return Err(CANCELLED.to_owned()),
            Err(Ended::TimedOut) => return Err(STOPPED.to_owned()),
            Err(Ended::NotStarted) => return Err(converter::MISSING.to_owned()),
            Ok(ran) if ran.success && out.is_file() => return Ok(out),
            Ok(ran) => {
                let why = links::message(&ran.errors);
                if why != FAILED {
                    said = why;
                }
                let _ = fs::remove_file(&out);
            }
        }
    }
    Err(said.to_owned())
}

/// What to download, and where to.
pub struct Wish<'a> {
    /// The address of the link.
    pub url: &'a str,
    /// What the file is named after.
    pub title: &'a str,
    /// Which streams to fetch and what to make of them.
    pub plan: &'a Plan,
    /// The folder the result goes into.
    pub dest: &'a Path,
}

fn steps(
    system: &impl Downloader,
    tools: &Tools,
    wish: &Wish,
    staging: &Path,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(f64, String),
    kept: &mut bool,
) -> Result<PathBuf, String> {
    let &Wish {
        url,
        title,
        plan,
        dest,
    } = wish;
    let temp = staging.join("tmp");
    fs::create_dir(&temp).map_err(|_| links::message("errno 28").to_owned())?;
    let mut progress = Progress::new(plan);
    let mut done = Vec::new();
    let ran = run(
        system,
        &tools.ytdlp,
        &fetch_args(&tools.qjs, url, plan, staging),
        &temp,
        cancelled,
        Limits {
            whole: None,
            silent: tools.silent,
            cap: u64::MAX,
            watch: None,
        },
        &mut |line| {
            if let Some(path) = links::done_path(line) {
                done.push(path.to_owned());
            } else if let Some((fraction, amount)) = progress.line(line) {
                on(fraction, amount);
            }
        },
    );
    match ran {
        Err(Ended::Cancelled) => return Err(CANCELLED.to_owned()),
        Err(Ended::TimedOut) => return Err(STOPPED.to_owned()),
        Err(Ended::NotStarted) => return Err(NOT_STARTED.to_owned()),
        Ok(ran) if !ran.success => return Err(links::message(&ran.errors).to_owned()),
        Ok(_) => {}
    }
    let inputs = fetched(plan, staging, &done).ok_or_else(|| {
        if matches!(plan.output, Output::Subtitles { .. }) {
            NO_SUBTITLES.to_owned()
        } else {
            FAILED.to_owned()
        }
    })?;
    on(FETCHED, String::new());
    let out = make(system, tools, plan, &inputs, staging, cancelled)?;
    let extension = out.extension().unwrap_or_default().to_string_lossy();
    let name = match &plan.output {
        Output::Subtitles { lang, .. } => format!("{}.{lang}.{extension}", file_name(title)),
        _ => format!("{}.{extension}", file_name(title)),
    };
    system.mark_downloaded(&out);
    let placed = system.place(&[(out.clone(), dest.to_path_buf(), name.clone())]);
    if let Some(path) = placed.into_iter().next().flatten() {
        return Ok(path);
    }
    // The download is finished and stays, under its own name and without what it was made from.
    *kept = true;
    let _ = fs::rename(&out, staging.join(&name));
    let _ = fs::remove_dir_all(&temp);
    for input in inputs {
        let _ = fs::remove_file(input);
    }
    Err(format!(
        "Could not move the downloaded file. It is kept in {}",
        converter::named(staging)
    ))
}

/// Downloads what `wish` says, never over a file that is there. No half file stays; a
/// finished one that could not be moved is kept and named.
pub fn fetch(
    system: &impl Downloader,
    tools: &Tools,
    wish: &Wish,
    cancelled: &AtomicBool,
    on: &mut dyn FnMut(f64, String),
) -> Outcome {
    let mut outcome = Outcome::default();
    let made = converter::create_staging(system, wish.dest).and_then(|(staging, record)| {
        let mut kept = false;
        let made = steps(system, tools, wish, &staging, cancelled, on, &mut kept);
        if kept {
            // Without its record no later start touches it.
            let _ = fs::remove_file(record);
        } else if remove(&staging) {
            let _ = fs::remove_file(record);
        } else {
            // A later start recycles it.
            outcome.leftover = Some("Some files are still in the Downloads folder".to_owned());
        }
        made
    });
    match made {
        Ok(path) => {
            // Without a fingerprint undo leaves the file alone.
            if let Ok(print) = fingerprint(&path) {
                outcome.created.push(Created { path, print });
            }
        }
        Err(why) => {
            if !cancelled.load(Ordering::SeqCst) {
                outcome.failed = 1;
                outcome.error = Some(why.clone());
            }
            outcome.said = Some(why);
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_there_already_is_never_used() {
        let root = std::env::temp_dir().join(format!("whirl-taken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("ask-0")).expect("folder");
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("ask-0"), root.join("ask-1")).expect("link");
        #[cfg(not(unix))]
        fs::write(root.join("ask-1"), "").expect("file");
        let made = own_folder(&root, "ask-", &AtomicU32::new(0)).expect("another name");
        assert_eq!(made, root.join("ask-2"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&made).expect("there").permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        for n in 3..TRIES {
            fs::create_dir(root.join(format!("ask-{n}"))).expect("folder");
        }
        assert_eq!(own_folder(&root, "ask-", &AtomicU32::new(0)), None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn variables_that_steer_python_or_the_tool_are_taken_away() {
        for name in [
            "PYTHONPATH",
            "pythonhome",
            "SSLKEYLOGFILE",
            "YTDLP_X",
            "_MEIPASS2",
        ] {
            assert!(changes_the_tool(name), "{name}");
        }
        for name in ["PATH", "HTTPS_PROXY", "SystemRoot"] {
            assert!(!changes_the_tool(name), "{name}");
        }
    }
}
