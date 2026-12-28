//! Carries out an action that was looked up in a session. `plan` says which calls that takes and
//! `perform` makes them, so tests can check the first without doing the second.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use index_apps::AppsError;
use index_apps::com::ComGuard;
use index_apps::launch::{LaunchKind, open_path};
use index_apps::run::run_typed;
use whirl_core::config::{Action, SystemCommand, TextOp};
use whirl_core::view::{Session, SessionAction};
use whirl_core::{keys, text};
use win::clipboard;
use win::media::MediaCmd;
use win::radios::RadioKind;
use windows::ApplicationModel::DataTransfer::Clipboard;

use crate::input::{self, NO_RETURN};
use crate::wheel::AppState;

const FAILED: &str = "Could not open it";
const NOT_FRONT: &str = "The app did not come to the front";
const NOT_YET: &str = "Not available yet";
const NO_TEXT: &str = "No text selected";
const TOO_LONG: &str = "The selection is too long";
/// Where the selection reader stops, so text this long may be cut short.
const READ_CAP: usize = 32 * 1024;
const VK_VOLUME_MUTE: u16 = 0xAD;
/// Time for a window to take the keyboard after it was focused.
const FOCUS_SETTLE: Duration = Duration::from_millis(80);
const BETWEEN_STEPS: Duration = Duration::from_millis(500);
/// How long a launched app has to come to the front before nothing more is done.
const APP_WAIT: Duration = Duration::from_secs(5);
const APP_POLL: Duration = Duration::from_millis(50);

/// One thing to do to the PC.
#[derive(Clone, Debug, PartialEq)]
enum Call {
    Open(String),
    /// Run like Win+R. Only ever built from the validated config.
    Run(String),
    System(SystemCommand),
    Switch(String),
    Focus(isize),
    /// Focus the window that was in front, before anything is sent to it.
    Return(isize),
    Paste(String),
    Keys(String),
    Snip,
    /// Note which windows there are, before a launch.
    Front,
    /// Wait for a new window to come to the front. `front` was in front before the launch.
    Await {
        front: isize,
        open: Vec<isize>,
    },
    Unavailable,
}

/// How a call ended, short of an error.
#[derive(Debug, PartialEq)]
enum Outcome {
    Done,
    /// The user said no to the elevation prompt, so nothing after it may run.
    Cancelled,
    /// Done, and this window is now the one to type into. 0 is none.
    Window(isize),
    /// The window in front, 0 for none or Whirl's, and every window there is.
    Before(isize, Vec<isize>),
}

fn call(action: &Action) -> Call {
    match action {
        Action::Open { target } => Call::Open(target.clone()),
        Action::Run { command } => Call::Run(command.clone()),
        Action::System { command } => Call::System(*command),
        Action::Switch { exe } => Call::Switch(exe.clone()),
        Action::Paste { text } => Call::Paste(text.clone()),
        Action::Snip => Call::Snip,
        Action::Keys { keys } => Call::Keys(keys.clone()),
        Action::Text { .. } | Action::Convert { .. } | Action::Combo { .. } => Call::Unavailable,
    }
}

/// The calls of each step. Only a first step returns to `previous`: a later one acts on whatever
/// the step before it brought forward.
fn plan(action: &SessionAction, previous: isize) -> Vec<Vec<Call>> {
    let steps = match action {
        SessionAction::Focus(hwnd) => return vec![vec![Call::Focus(*hwnd)]],
        SessionAction::Config(Action::Combo { steps }) => steps.as_slice(),
        SessionAction::Config(action) => std::slice::from_ref(action),
        // Carried out by the converter, never here.
        SessionAction::Convert(_) | SessionAction::InstallFilee => return Vec::new(),
    };
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let call = call(step);
            if i == 0 && matches!(call, Call::Paste(_) | Call::Keys(_)) {
                vec![Call::Return(previous), call]
            } else {
                vec![call]
            }
        })
        .collect()
}

/// True when the action starts by bringing something else to the front.
pub fn launches(action: &SessionAction) -> bool {
    let search = Action::Text { op: TextOp::Search };
    matches!(action, SessionAction::Config(action) if *action == search)
        || matches!(
            plan(action, 0).first().and_then(|step| step.first()),
            Some(Call::Open(_) | Call::Run(_) | Call::Switch(_) | Call::Focus(_) | Call::Snip)
                | Some(Call::System(SystemCommand::WhirlSettings))
        )
}

/// What a text action does with the selection.
#[derive(Debug, PartialEq)]
enum TextStep {
    Search(String),
    Copy(String),
    /// Type this over the selection.
    Replace(String),
    Count(String),
}

fn text_step(op: TextOp, selection: Option<&str>) -> Result<TextStep, String> {
    let selected = selection.ok_or(NO_TEXT)?;
    // A search only takes the start. Anything else would silently lose the rest.
    if op != TextOp::Search && selected.chars().count() >= READ_CAP {
        return Err(TOO_LONG.to_owned());
    }
    let changed = match op {
        TextOp::Search => return Ok(TextStep::Search(text::search_url(selected))),
        TextOp::Copy => return Ok(TextStep::Copy(selected.to_owned())),
        TextOp::Count => return Ok(TextStep::Count(text::count(selected))),
        TextOp::Upper => text::upper(selected),
        TextOp::Lower => text::lower(selected),
        TextOp::Title => text::title(selected),
        TextOp::Kebab => text::kebab(selected),
    };
    // Typing nothing over a selection could delete it.
    if changed.is_empty() {
        return Err("Nothing to change".to_owned());
    }
    Ok(TextStep::Replace(changed))
}

/// Returns a note for the wheel to show.
fn text_action(step: TextStep, previous: isize) -> Result<Option<String>, String> {
    match step {
        TextStep::Search(url) => launch(|| open_path(Path::new(&url))).map(|_| None),
        TextStep::Copy(text) => clipboard::write_text(&text)
            .map(|()| Some("Copied".to_owned()))
            .map_err(|_| "Could not copy it".to_owned()),
        TextStep::Replace(text) => {
            focus(previous, NO_RETURN)?;
            input::paste(&text, previous).map(|()| None)
        }
        TextStep::Count(counted) => Ok(Some(counted)),
    }
}

/// The launch errors hold the target, so they are replaced, never passed on.
fn launch(start: impl FnOnce() -> Result<(), AppsError>) -> Result<Outcome, String> {
    let _com = ComGuard::new().map_err(|_| FAILED.to_owned())?;
    outcome(start())
}

fn outcome(launched: Result<(), AppsError>) -> Result<Outcome, String> {
    match launched {
        Ok(()) => Ok(Outcome::Done),
        Err(AppsError::Cancelled) => Ok(Outcome::Cancelled),
        Err(_) => Err(FAILED.to_owned()),
    }
}

fn system(command: SystemCommand) -> Result<(), String> {
    let failed = |_| "Windows would not do it".to_owned();
    match command {
        SystemCommand::Lock => win::power::lock().map_err(failed),
        SystemCommand::Sleep => win::power::sleep().map_err(failed),
        SystemCommand::Restart => win::power::restart().map_err(failed),
        SystemCommand::ShutDown => win::power::shutdown().map_err(failed),
        SystemCommand::DarkMode => {
            win::personalize::set_dark_mode(win::personalize::DarkMode::Toggle)
                .map(drop)
                .map_err(failed)
        }
        SystemCommand::Mute => input::press_system_key(VK_VOLUME_MUTE),
        SystemCommand::PlayPause => media(MediaCmd::PlayPause),
        SystemCommand::NextTrack => media(MediaCmd::Next),
        SystemCommand::PreviousTrack => media(MediaCmd::Previous),
        SystemCommand::Wifi => {
            let on = win::radios::radio_state(RadioKind::Wifi)
                .map_err(failed)?
                .ok_or("No Wi-Fi adapter")?;
            win::radios::set_radio(RadioKind::Wifi, !on).map_err(failed)
        }
        SystemCommand::ClearClipboardHistory => match Clipboard::ClearHistory() {
            Ok(true) => Ok(()),
            Ok(false) => Err("Clipboard history is off".to_owned()),
            Err(_) => Err("Windows would not do it".to_owned()),
        },
        SystemCommand::WhirlSettings => Err(NOT_YET.to_owned()),
    }
}

fn media(command: MediaCmd) -> Result<(), String> {
    match win::media::control(command) {
        Ok(true) => Ok(()),
        Ok(false) => Err("Nothing is playing".to_owned()),
        Err(_) => Err("Windows would not do it".to_owned()),
    }
}

fn switch(exe: &str) -> Result<Outcome, String> {
    let window = win::windows::list_windows()
        .map_err(|_| "Could not list the windows")?
        .into_iter()
        .find(|w| w.exe.eq_ignore_ascii_case(exe))
        .ok_or_else(|| format!("{exe} is not open"))?;
    focus(window.hwnd, "Could not switch to it")
}

fn focus(hwnd: isize, failed: &str) -> Result<Outcome, String> {
    if hwnd == 0 || input::is_ours(hwnd) {
        return Err(failed.to_owned());
    }
    win::windows::focus(hwnd).map_err(|_| failed.to_owned())?;
    thread::sleep(FOCUS_SETTLE);
    Ok(Outcome::Window(hwnd))
}

/// What the window now in front means while a launch is waited for.
#[derive(Debug, PartialEq)]
enum Seen {
    Wait,
    /// A new window: type into this one.
    Take,
    /// The user went to a window that was already open, so nothing is typed.
    Stop,
}

/// `front` was in front before the launch and `open` holds every window from then.
fn judge(front: isize, open: &[isize], now: isize, ours: bool, visible: bool) -> Seen {
    if now == 0 || ours || now == front {
        Seen::Wait
    } else if open.contains(&now) {
        Seen::Stop
    } else if visible {
        Seen::Take
    } else {
        Seen::Wait
    }
}

fn await_window(front: isize, open: &[isize]) -> Result<Outcome, String> {
    let end = Instant::now() + APP_WAIT;
    loop {
        let (now, ours) = input::foreground();
        match judge(front, open, now, ours, input::is_visible(now)) {
            Seen::Take => {
                thread::sleep(FOCUS_SETTLE);
                return Ok(Outcome::Window(now));
            }
            Seen::Wait if Instant::now() < end => thread::sleep(APP_POLL),
            Seen::Wait | Seen::Stop => return Err(NOT_FRONT.to_owned()),
        }
    }
}

fn chords(written: &str) -> Result<Vec<keys::Chord>, String> {
    // Validation parsed it already, so this cannot fail for a loaded config.
    keys::parse(written).map_err(|_| "That shortcut is not valid".to_owned())
}

fn perform(call: Call, expected: isize) -> Result<Outcome, String> {
    let done = |()| Outcome::Done;
    match call {
        Call::Open(target) => launch(|| open_path(Path::new(&target))),
        Call::Run(command) => launch(|| run_typed(&command, LaunchKind::Normal)),
        Call::Snip => launch(|| open_path(Path::new("ms-screenclip:"))),
        Call::System(command) => system(command).map(done),
        Call::Switch(exe) => switch(&exe),
        Call::Focus(hwnd) => focus(hwnd, "Could not switch to it"),
        Call::Return(hwnd) => focus(hwnd, NO_RETURN),
        Call::Paste(text) => input::paste(&text, expected).map(done),
        Call::Keys(written) => input::send_chords(&chords(&written)?, expected).map(done),
        Call::Front => {
            let (now, ours) = input::foreground();
            let front = if ours { 0 } else { now };
            Ok(Outcome::Before(front, input::top_level_windows()?))
        }
        Call::Await { front, open } => await_window(front, &open),
        Call::Unavailable => Err(NOT_YET.to_owned()),
    }
}

/// True when a later step types into what a launch brings forward, with no switch in between.
fn types_later(rest: &[Vec<Call>]) -> bool {
    rest.iter()
        .flatten()
        .take_while(|call| !matches!(call, Call::Switch(_) | Call::Focus(_)))
        .any(|call| matches!(call, Call::Paste(_) | Call::Keys(_)))
}

/// Makes the calls in order, keeping track of the window to type into: `previous` at first, then
/// whatever a switch or a launch brought forward. Stops at the first error or cancelled prompt.
fn carry_out(
    steps: &[Vec<Call>],
    combo: bool,
    previous: isize,
    pause: Duration,
    mut perform: impl FnMut(Call, isize) -> Result<Outcome, String>,
) -> Result<(), String> {
    let mut expected = previous;
    for (i, step) in steps.iter().enumerate() {
        if i > 0 {
            thread::sleep(pause);
        }
        let mut make = |call, expected| {
            perform(call, expected).map_err(|error| {
                if combo {
                    format!("Step {} failed: {error}", i + 1)
                } else {
                    error
                }
            })
        };
        for call in step {
            let awaits = matches!(call, Call::Open(_) | Call::Run(_))
                && types_later(steps.get(i + 1..).unwrap_or_default());
            let mut before = previous;
            let mut open = Vec::new();
            if awaits && let Outcome::Before(front, windows) = make(Call::Front, expected)? {
                // The hidden wheel may still be in front; the user's window is then `previous`.
                if front != 0 {
                    before = front;
                }
                open = windows;
            }
            match make(call.clone(), expected)? {
                Outcome::Cancelled => return Ok(()),
                Outcome::Window(hwnd) => expected = hwnd,
                Outcome::Done | Outcome::Before(..) => {}
            }
            let wait = Call::Await {
                front: before,
                open,
            };
            if awaits && let Outcome::Window(hwnd) = make(wait, expected)? {
                expected = hwnd;
            }
        }
    }
    Ok(())
}

/// Blocks, so call it off the main thread. A note or an error is text for the wheel to show.
pub fn run(
    app: &AppState,
    action: SessionAction,
    session: Session,
    previous: isize,
) -> Result<Option<String>, String> {
    if let SessionAction::Config(Action::Text { op }) = action {
        return text_action(text_step(op, session.selection.as_deref())?, previous);
    }
    let combo = matches!(action, SessionAction::Config(Action::Combo { .. }));
    let steps = plan(&action, previous);
    carry_out(
        &steps,
        combo,
        previous,
        BETWEEN_STEPS,
        |call, expected| match call {
            // Quit ends a combo between its calls.
            _ if app.quitting() => Ok(Outcome::Cancelled),
            // Needs the app, which `perform` does not take.
            Call::System(SystemCommand::WhirlSettings) => {
                app.host.open_settings();
                Ok(Outcome::Done)
            }
            call => perform(call, expected),
        },
    )
    .map(|()| None)
}

/// The only thing about an action that goes into the log.
pub fn kind(action: &SessionAction) -> &'static str {
    let action = match action {
        SessionAction::Config(action) => action,
        SessionAction::Focus(_) => return "focus",
        SessionAction::Convert(_) => return "convert",
        SessionAction::InstallFilee => return "install",
    };
    match action {
        Action::Open { .. } => "open",
        Action::Run { .. } => "run",
        Action::System { .. } => "system",
        Action::Switch { .. } => "switch",
        Action::Paste { .. } => "paste",
        Action::Snip => "snip",
        Action::Keys { .. } => "keys",
        Action::Text { .. } => "text",
        Action::Convert { .. } => "convert",
        Action::Combo { .. } => "combo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(action: Action) -> Vec<Vec<Call>> {
        plan(&SessionAction::Config(action), 42)
    }

    fn keys_action() -> Action {
        Action::Keys {
            keys: "F5".to_owned(),
        }
    }

    fn paste_action() -> Action {
        Action::Paste {
            text: "hi".to_owned(),
        }
    }

    #[test]
    fn a_combo_takes_no_step_while_quitting() {
        // A step with nothing to carry out, so a step that is taken only fails.
        let step = Action::Convert {
            source: whirl_core::config::ConvertSource::Pick,
        };
        let combo = SessionAction::Config(Action::Combo { steps: vec![step] });
        let app = crate::wheel::fake::app();
        let session = || Session {
            model: crate::wheel::sample(&app),
            actions: Default::default(),
            files: Vec::new(),
            selection: None,
        };
        assert!(run(&app, combo.clone(), session(), 0).is_err());
        app.set_quitting(true);
        assert_eq!(run(&app, combo, session(), 0), Ok(None));
    }

    #[test]
    fn each_action_leads_to_its_call() {
        let command = "cmd /k ipconfig".to_owned();
        assert_eq!(
            single(Action::Run {
                command: command.clone()
            }),
            [[Call::Run(command)]]
        );
        assert_eq!(single(Action::Snip), [[Call::Snip]]);
        assert_eq!(
            single(Action::System {
                command: SystemCommand::Lock
            }),
            [[Call::System(SystemCommand::Lock)]]
        );
        let exe = "code.exe".to_owned();
        assert_eq!(
            single(Action::Switch { exe: exe.clone() }),
            [[Call::Switch(exe)]]
        );
        assert_eq!(plan(&SessionAction::Focus(9), 42), [[Call::Focus(9)]]);
    }

    #[test]
    fn paste_and_keys_return_to_the_previous_window_first() {
        assert_eq!(
            single(paste_action()),
            [[Call::Return(42), Call::Paste("hi".to_owned())]]
        );
        assert_eq!(
            single(keys_action()),
            [[Call::Return(42), Call::Keys("F5".to_owned())]]
        );
    }

    #[test]
    fn only_the_first_combo_step_returns() {
        let first = single(Action::Combo {
            steps: vec![keys_action(), paste_action()],
        });
        assert_eq!(first[0], [Call::Return(42), Call::Keys("F5".to_owned())]);
        assert_eq!(first[1], [Call::Paste("hi".to_owned())]);
        let later = single(Action::Combo {
            steps: vec![Action::Snip, keys_action()],
        });
        assert_eq!(later[1], [Call::Keys("F5".to_owned())]);
    }

    const PREVIOUS: isize = 42;

    /// Carries out a combo against a fake desktop. Returns the result and each call with the
    /// window it was told to expect.
    fn drive(
        steps: Vec<Action>,
        reply: impl Fn(&Call) -> Result<Outcome, String>,
    ) -> (Result<(), String>, Vec<(Call, isize)>) {
        let steps = single(Action::Combo { steps });
        let mut made = Vec::new();
        let got = carry_out(&steps, true, PREVIOUS, Duration::ZERO, |call, expected| {
            made.push((call.clone(), expected));
            reply(&call)
        });
        (got, made)
    }

    fn desktop(call: &Call) -> Result<Outcome, String> {
        Ok(match call {
            Call::Return(hwnd) => Outcome::Window(*hwnd),
            Call::Switch(_) => Outcome::Window(7),
            Call::Front => Outcome::Before(0, vec![PREVIOUS, 9]),
            Call::Await { .. } => Outcome::Window(8),
            _ => Outcome::Done,
        })
    }

    fn run_action() -> Action {
        Action::Run {
            command: "cmd".to_owned(),
        }
    }

    /// The window the last call, a typing one, was told to expect.
    fn typed_into(steps: Vec<Action>) -> isize {
        let (got, made) = drive(steps, desktop);
        assert_eq!(got, Ok(()));
        let (call, expected) = made.last().unwrap();
        assert!(matches!(call, Call::Keys(_) | Call::Paste(_)));
        *expected
    }

    #[test]
    fn a_first_step_types_into_the_previous_window() {
        assert_eq!(typed_into(vec![Action::Snip, keys_action()]), PREVIOUS);
        let (_, made) = drive(vec![keys_action(), Action::Snip], desktop);
        assert_eq!(made[1], (Call::Keys("F5".to_owned()), PREVIOUS));
    }

    #[test]
    fn a_switch_step_sets_the_window() {
        let switch = Action::Switch {
            exe: "code.exe".to_owned(),
        };
        assert_eq!(typed_into(vec![switch.clone(), keys_action()]), 7);
        // Any other step keeps it.
        assert_eq!(typed_into(vec![switch, Action::Snip, paste_action()]), 7);
    }

    #[test]
    fn a_launch_waits_for_the_window_it_brings_forward() {
        assert_eq!(typed_into(vec![run_action(), keys_action()]), 8);
        let (_, made) = drive(vec![run_action(), keys_action()], desktop);
        // With only the wheel in front, the previous window is the one from before.
        let wait = Call::Await {
            front: PREVIOUS,
            open: vec![PREVIOUS, 9],
        };
        assert_eq!(made[2].0, wait);
    }

    #[test]
    fn only_a_new_visible_window_is_typed_into() {
        let open = [PREVIOUS, 9];
        for (now, ours, visible, want) in [
            (PREVIOUS, false, true, Seen::Wait),
            (0, false, false, Seen::Wait),
            (10, true, true, Seen::Wait),
            (10, false, false, Seen::Wait),
            (10, false, true, Seen::Take),
            // Such as a chat window the user clicks while the app is still starting.
            (9, false, true, Seen::Stop),
        ] {
            assert_eq!(judge(PREVIOUS, &open, now, ours, visible), want, "{now}");
        }
    }

    #[test]
    fn a_launch_with_nothing_to_type_does_not_wait() {
        let (_, made) = drive(vec![run_action(), Action::Snip], desktop);
        assert_eq!(made.len(), 2);
    }

    #[test]
    fn an_app_that_never_comes_forward_stops_the_combo() {
        let (got, made) = drive(vec![run_action(), keys_action()], |call| match call {
            Call::Await { .. } => Err(NOT_FRONT.to_owned()),
            call => desktop(call),
        });
        assert_eq!(got, Err(format!("Step 1 failed: {NOT_FRONT}")));
        assert!(matches!(made.last(), Some((Call::Await { .. }, _))));
    }

    #[test]
    fn a_cancelled_prompt_sends_nothing_after_it() {
        let (got, made) = drive(vec![run_action(), keys_action()], |call| match call {
            Call::Run(_) => Ok(Outcome::Cancelled),
            call => desktop(call),
        });
        assert_eq!(got, Ok(()));
        assert!(matches!(made.last(), Some((Call::Run(_), _))));
        assert_eq!(outcome(Err(AppsError::Cancelled)), Ok(Outcome::Cancelled));
    }

    #[test]
    fn a_failed_return_sends_nothing() {
        let (got, made) = drive(vec![keys_action(), Action::Snip], |_| {
            Err(NO_RETURN.to_owned())
        });
        assert_eq!(got, Err(format!("Step 1 failed: {NO_RETURN}")));
        assert_eq!(made, [(Call::Return(PREVIOUS), PREVIOUS)]);
    }

    #[test]
    fn a_combo_stops_at_the_failed_step() {
        let (got, made) = drive(
            vec![Action::Snip, run_action(), Action::Snip],
            |call| match call {
                Call::Run(_) => Err("no".to_owned()),
                call => desktop(call),
            },
        );
        assert_eq!(got, Err("Step 2 failed: no".to_owned()));
        assert_eq!(made.len(), 2);
    }

    #[test]
    fn text_actions_need_a_whole_selection() {
        assert_eq!(text_step(TextOp::Copy, None), Err(NO_TEXT.to_owned()));
        assert_eq!(
            text_step(TextOp::Upper, Some("ab")),
            Ok(TextStep::Replace("AB".to_owned()))
        );
        assert!(text_step(TextOp::Kebab, Some("!!")).is_err());
        let long = "a".repeat(READ_CAP);
        for op in [TextOp::Copy, TextOp::Upper, TextOp::Count] {
            assert_eq!(text_step(op, Some(&long)), Err(TOO_LONG.to_owned()));
        }
        assert!(matches!(
            text_step(TextOp::Search, Some(&long)),
            Ok(TextStep::Search(_))
        ));
        assert!(launches(&SessionAction::Config(Action::Text {
            op: TextOp::Search
        })));
    }

    #[test]
    fn focus_is_left_alone_for_things_that_come_forward() {
        assert!(launches(&SessionAction::Focus(1)));
        assert!(launches(&SessionAction::Config(Action::Snip)));
        assert!(!launches(&SessionAction::Config(keys_action())));
        assert!(!launches(&SessionAction::Config(Action::System {
            command: SystemCommand::Mute
        })));
    }
}
