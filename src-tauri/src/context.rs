//! What is in front when the wheel is asked for: the selected text and the app. Nothing read here
//! is logged, apart from which wheel it led to.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use index_apps::com::ComGuard;
use whirl_core::config::Config;
use whirl_core::view::{Context, Mode, Session, config_session};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};

use crate::input;

/// How long an open waits for the selection.
const READ_LIMIT: Duration = Duration::from_millis(60);

type Reply = mpsc::Sender<Option<String>>;

/// The one thread that asks UI Automation for the selection. It keeps COM ready between opens.
pub struct Reader {
    requests: mpsc::Sender<Reply>,
    /// A read is still running.
    busy: Arc<AtomicBool>,
}

impl Reader {
    pub fn start() -> Self {
        Self::with(uia_reader)
    }

    /// `start` runs on the new thread and returns what does one read there.
    fn with<R: FnMut() -> Option<String>>(start: impl FnOnce() -> R + Send + 'static) -> Self {
        let (requests, queue) = mpsc::channel::<Reply>();
        let busy = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&busy);
        let spawned = thread::Builder::new()
            .name("selection".to_owned())
            .spawn(move || {
                let mut read = start();
                for reply in queue {
                    let text = read();
                    done.store(false, Ordering::SeqCst);
                    // Nobody waits for a late answer; the text is dropped with it.
                    let _ = reply.send(text);
                }
            });
        if spawned.is_err() {
            tracing::warn!("selection thread failed to start");
        }
        Self { requests, busy }
    }

    /// The selected text, or `None` when there is none, it is not read within `limit`, or the
    /// read of an earlier open is still running.
    fn selection(&self, limit: Duration) -> Option<String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return None;
        }
        let (reply, answer) = mpsc::channel();
        self.requests.send(reply).ok()?;
        let text = answer.recv_timeout(limit).ok().flatten();
        text.filter(|text| !text.trim().is_empty())
    }
}

/// Reads through Flick's UI Automation helper, which never touches the clipboard or sends keys.
fn uia_reader() -> impl FnMut() -> Option<String> {
    let com = ComGuard::new().ok();
    // SAFETY: COM was initialised on this thread just above and stays so while `com` lives.
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();
    move || {
        let _com = &com;
        // SAFETY: a live interface made on this thread.
        let focused = unsafe { uia.as_ref()?.GetFocusedElement() }.ok()?;
        // A password field is never read, nor one that cannot say whether it is one.
        // SAFETY: a live element returned just above.
        if unsafe { focused.CurrentIsPassword() }.ok()?.as_bool() {
            return None;
        }
        win::uia::selected_text_uia().ok().flatten()
    }
}

/// Selected text wins, then a listed app, then the everyday wheel.
fn choose<'a>(cfg: &Config, selection: Option<&str>, exe: Option<&'a str>) -> Context<'a> {
    if selection.is_some() {
        return Context::Text;
    }
    match exe {
        Some(exe) if cfg.apps.iter().any(|app| app.exe == exe) => Context::App(exe),
        _ => Context::Everyday,
    }
}

/// The session for a shortcut press. Call it before the wheel takes focus from `foreground`.
pub fn session(reader: &Reader, config: &Mutex<Config>, foreground: isize, id: u32) -> Session {
    let began = Instant::now();
    let (selection, exe) = if input::is_ours(foreground) {
        (None, None)
    } else {
        let exe = win::foreground::foreground_app().ok().flatten();
        let exe = exe.map(|exe| exe.to_lowercase());
        (reader.selection(READ_LIMIT), exe)
    };
    let config = config.lock().unwrap_or_else(PoisonError::into_inner);
    let context = choose(&config, selection.as_deref(), exe.as_deref());
    let kind = match context {
        Context::Everyday => "everyday",
        Context::Text => "text",
        Context::App(_) => "app",
    };
    let mut session = config_session(&config, context, id, Mode::Hotkey);
    session.selection = selection;
    tracing::info!("context kind={kind} ms={}", began.elapsed().as_millis());
    session
}

#[cfg(test)]
mod tests {
    use super::*;
    use whirl_core::defaults::defaults;

    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn a_read_returns_the_text_and_blank_is_nothing() {
        let mut texts = ["a b", " \r\n"].into_iter();
        let reader = Reader::with(move || move || texts.next().map(str::to_owned));
        assert_eq!(reader.selection(LONG).as_deref(), Some("a b"));
        assert_eq!(reader.selection(LONG), None);
    }

    #[test]
    fn a_read_still_running_is_not_waited_for_again() {
        let (release, held) = mpsc::channel::<()>();
        let reader = Reader::with(move || {
            move || {
                let _ = held.recv();
                Some("late".to_owned())
            }
        });
        assert_eq!(reader.selection(Duration::from_millis(5)), None);
        let began = Instant::now();
        assert_eq!(reader.selection(LONG), None);
        assert!(began.elapsed() < LONG);
        drop(release);
    }

    #[test]
    fn selection_wins_over_the_app_and_unknown_apps_get_the_everyday_wheel() {
        let cfg = defaults();
        let code = Some("code.exe");
        assert_eq!(choose(&cfg, Some("x"), code), Context::Text);
        assert_eq!(choose(&cfg, None, code), Context::App("code.exe"));
        assert_eq!(choose(&cfg, None, Some("other.exe")), Context::Everyday);
        assert_eq!(choose(&cfg, None, None), Context::Everyday);
    }
}
