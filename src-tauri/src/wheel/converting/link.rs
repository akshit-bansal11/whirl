//! A dragged link: the wheel asks what it offers, and a pick downloads it. The address stays in
//! Rust, and nothing here logs it, a title or a path.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use whirl_core::convert::ConvertOp;
use whirl_core::links::{self, GET_TOOLS, LOCAL, Link, Plan};
use whirl_core::view::{Mode, Session, convert_session};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

use super::{
    Job, bare, done, end_loading, load_failed, loaded, loading, progress, replace, show_in,
};
use crate::converter::Outcome;
use crate::video::{self, Unready};
use crate::wheel::{AppState, close, current, lock};
use crate::{drag, settings_ui, shell, ui, window};

/// The link of the open wheel.
pub struct Open {
    session: u32,
    url: String,
    title: String,
    /// What the entries download, once the site has answered.
    plans: Vec<Plan>,
}

const DROP_HERE: &str = "Drop the link here";
const ASKING: &str = "Asking the site...";

/// The language Windows is shown in, as "de". "en" if it cannot be said.
fn language() -> String {
    let mut name = [0u16; 85];
    // SAFETY: the buffer is given with its length.
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(name.get(..length).unwrap_or_default())
        .split('-')
        .next()
        .filter(|l| !l.is_empty())
        .unwrap_or("en")
        .to_owned()
}

/// A drag with this link is over the drag wheel `id`. True when a drop would be taken.
pub fn enter(app: &AppState, id: u32, link: Link) -> bool {
    let Link::Web(url) = link else {
        // The note closes on its own timer, not with the drag.
        drag::end();
        show_in(app, id, LOCAL.to_owned(), false);
        return false;
    };
    // The same drag came back: the wheel is already drawn for it.
    if lock(&app.link)
        .as_ref()
        .is_some_and(|open| open.session == id && open.url == url)
    {
        return true;
    }
    let host = links::host(&url).to_owned();
    let mut model = bare(id, Mode::Drag, host.clone(), false);
    model.loading = Some(DROP_HERE.to_owned());
    let next = Session {
        model,
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    };
    if !replace(app, id, next) {
        return false;
    }
    *lock(&app.link) = Some(Open {
        session: id,
        url,
        title: host,
        plans: Vec::new(),
    });
    true
}

/// The link was released on the wheel: only now is anything asked of the network. True when
/// the wheel stays.
pub fn dropped(app: &AppState, link: &Link) -> bool {
    let Link::Web(url) = link else {
        return false;
    };
    let id = lock(&app.link)
        .as_ref()
        .filter(|open| open.url == *url)
        .map(|open| open.session);
    let Some(id) = id.filter(|id| current(app) == Some(*id)) else {
        return false;
    };
    app.dropped.store(id, Ordering::Relaxed);
    let Some(cancel) = loading(app, id, ASKING) else {
        return false;
    };
    let (app, url) = (app.clone(), url.clone());
    thread::spawn(move || {
        let answer = match video::tools() {
            Err(Unready::Missing) => Ok(None),
            Err(Unready::Why(why)) => Err(why),
            Ok(tools) => video::ask(&tools, &url, &cancel).map(Some),
        };
        if !cancel.load(Ordering::SeqCst) {
            app.post(move |app| offer(app, id, answer));
        }
    });
    true
}

/// The site answered. `Ok(None)`: the download tools are not there.
fn offer(app: &AppState, id: u32, answer: Result<Option<links::Listing>, String>) {
    match answer {
        Err(why) => {
            load_failed(app, id, why);
        }
        Ok(None) => {
            loaded(app, id, &links::tools_menu());
        }
        Ok(Some(listing)) => {
            let (menu, plans) = links::menu(&listing, &language());
            let title = {
                let mut open = lock(&app.link);
                let Some(open) = open.as_mut().filter(|o| o.session == id) else {
                    return;
                };
                if !listing.title.is_empty() {
                    open.title.clone_from(&listing.title);
                }
                open.plans = plans;
                open.title.clone()
            };
            if end_loading(app, id) {
                replace(app, id, convert_session(&menu, title, id, Mode::Drag));
            }
        }
    }
}

/// A pick on the wheel `id`. `None` when that wheel is not one of a link.
pub(super) fn start(app: &AppState, id: u32, op: &ConvertOp) -> Option<Result<(), String>> {
    let (url, title, plan) = {
        let open = lock(&app.link);
        let open = open.as_ref().filter(|o| o.session == id)?;
        // "Best quality" has no option and is the first plan.
        let at = op.option.as_deref().map_or(Some(0), |o| o.parse().ok());
        let plan = at.and_then(|at: usize| open.plans.get(at)).cloned();
        (open.url.clone(), open.title.clone(), plan)
    };
    if op.to == GET_TOOLS {
        close(app, "run");
        settings_ui::want_addons();
        app.host.open_settings();
        return Some(Ok(()));
    }
    let Some(plan) = plan else {
        return Some(Err("Unknown item".to_owned()));
    };
    let mut job = lock(&app.job);
    if job.is_some() {
        drop(job);
        show_in(app, id, "Still converting".to_owned(), false);
        return Some(Ok(()));
    }
    // No second start from this wheel.
    if let Some(open) = lock(&app.session)
        .as_mut()
        .filter(|s| s.model.session == id)
    {
        open.actions.clear();
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *job = Some(Job {
        session: id,
        cancel: Arc::clone(&cancel),
        bounds: window::place(),
        hushed: false,
    });
    drop(job);
    app.dropped.store(0, Ordering::Relaxed);
    app.host.set_converting(true);
    ui::progress(0.0);
    ui::amount(String::new());
    tracing::info!("run kind=download");
    let app = app.clone();
    thread::spawn(move || {
        let outcome = run(&app, id, &url, &title, &plan, &cancel);
        app.post(move |app| done(app, Some(outcome), Vec::new()));
    });
    Some(Ok(()))
}

fn run(
    app: &AppState,
    id: u32,
    url: &str,
    title: &str,
    plan: &Plan,
    cancel: &AtomicBool,
) -> Outcome {
    let failed = |why: String| Outcome {
        failed: 1,
        error: Some(why.clone()),
        said: Some(why),
        ..Outcome::default()
    };
    let tools = match video::tools() {
        Ok(tools) => tools,
        Err(Unready::Missing) => return failed("The download tools are not installed".to_owned()),
        Err(Unready::Why(why)) => return failed(why),
    };
    let dest = match shell::downloads() {
        Ok(dest) => dest,
        Err(why) => return failed(why),
    };
    video::fetch(
        &tools,
        url,
        title,
        plan,
        &dest,
        cancel,
        &mut |fraction, amount| {
            if current(app) == Some(id) {
                progress(app, fraction);
                app.post(move |_| ui::amount(amount));
            }
        },
    )
}
