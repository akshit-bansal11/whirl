//! Reading the file, saving it by itself, closing, and the results of the slow threads.

use super::*;

/// Reads the file and what else the window shows.
pub(super) fn load(win: &Win) {
    // A shell call, so made while nothing is borrowed.
    let downloads = win.app.downloads();
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    stop_timer(win);
    state.pending = false;
    state.valid = None;
    state.asking = false;
    state.saved = false;
    let page = state.model.as_ref().map_or_else(Page::default, |m| m.page);
    // A download goes on over a reload, so what it is for is kept.
    let kept = state.model.as_mut().map(|m| std::mem::take(&mut m.addons));
    match settings::load(&*win.app, &mut state.seen) {
        Ok(view) => {
            let mut model = Model::new(view.config);
            model.page = page;
            model.addons = kept.unwrap_or_else(|| {
                Addons::new(
                    win.app.addons_page(),
                    win.app.addon_list(),
                    win.app.addon_dir(),
                )
            });
            model.addons.scan();
            model.autostart = win.app.autostart().unwrap_or(false);
            model.own = win.app.own_icons();
            model.downloads = downloads;
            model.want_websites();
            state.model = Some(model);
            ask_icons(win, state);
            state.problem = view.problem;
            state.load_error.clear();
            let send = state.send.clone();
            let app = win.app.clone();
            slow(win.window, send.clone(), move || {
                Work::Apps(app.apps().unwrap_or_default())
            });
            let app = win.app.clone();
            slow(win.window, send, move || {
                Work::Options(app.converter_options())
            });
        }
        Err(e) => {
            state.model = None;
            state.load_error = e;
            // There is nowhere to show a download now.
            stop_download(state);
        }
    }
}

/// Runs `job` on a thread of its own and hands the result to the window, if it is still there.
fn slow(window: HWND, send: mpsc::Sender<Work>, job: impl FnOnce() -> Work + Send + 'static) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        if send.send(job()).is_ok() {
            post(HWND(window as *mut c_void), APP_WORK, 0, 0);
        }
    });
}

/// Asks for the icons that items wait for.
fn ask_icons(win: &Win, state: &mut State) {
    let pending = state.pending;
    let Some(model) = &mut state.model else {
        return;
    };
    model.drop_stale_wants();
    let new: Vec<(What, String)> = model
        .wanted
        .iter()
        // A site is asked once the switch is saved as on, which the helper checks too.
        .filter(|(what, _)| !(pending && matches!(what, What::Site(_))))
        .filter(|entry| !model.asked.contains(entry))
        .cloned()
        .collect();
    for (what, old) in new {
        model.asked.push((what.clone(), old.clone()));
        let send = state.send.clone();
        let window = win.window.0 as isize;
        let of = what.clone();
        win.app.request_icon(
            what,
            Box::new(move |answer| {
                if send.send(Work::Icon(of, old, answer)).is_ok() {
                    post(HWND(window as *mut c_void), APP_WORK, 0, 0);
                }
            }),
        );
    }
}

pub(super) fn stop_timer(win: &Win) {
    // SAFETY: fails when there is no timer, which is fine.
    let _ = unsafe { KillTimer(Some(win.window), TIMER) };
}

pub(super) fn start_timer(win: &Win, timer: usize, ms: u32) {
    // SAFETY: the timer belongs to our window.
    unsafe { SetTimer(Some(win.window), timer, ms, None) };
}

/// Starts the wait before a save.
pub(super) fn schedule(win: &Win, state: &mut State) {
    state.pending = true;
    state.saved = false;
    if let Some(model) = &mut state.model {
        model.errors.clear();
    }
    start_timer(win, TIMER, AUTOSAVE_MS);
}

/// Writes the pending edit, if there is one.
pub(super) fn flush(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    stop_timer(win);
    save(win, state);
    ask_icons(win, state);
}

fn save(win: &Win, state: &mut State) {
    let Some(model) = &mut state.model else {
        return;
    };
    if !state.pending {
        return;
    }
    match settings::save(&*win.app, &mut state.seen, model.config()) {
        Ok(warning) => {
            // The question goes with the edit it was about, and a Quit that waits is called off:
            // unless something refused is still typed, which this save did not write.
            if !model.has_typed() {
                if state.asking {
                    win.shared.kept.store(true, Ordering::SeqCst);
                }
                state.asking = false;
            }
            state.pending = false;
            // A shutdown must not write an older state over this one.
            state.valid = None;
            state.saved = true;
            state.problem = warning.map(str::to_owned);
            model.errors.clear();
        }
        Err(errors) => model.errors = errors,
    }
}

/// Windows is shutting down and nobody can be asked: writes the last edit that is valid.
pub(super) fn save_what_is_valid(win: &Win) {
    flush(win);
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    if state.pending
        && let Some(valid) = &state.valid
        && let Err(errors) = settings::save(&*win.app, &mut state.seen, valid)
    {
        tracing::warn!("not saved at shutdown, errors={}", errors.len());
    }
}

/// Asks the dialog on top to close.
pub(super) fn close_dialog(win: &Win) {
    // SAFETY: a plain query.
    let top = unsafe { GetLastActivePopup(win.window) };
    if top != win.window {
        post(top, WM_CLOSE, 0, 0);
    }
}

/// Saves and closes. With an edit that cannot be saved it asks first.
pub(super) fn close_window(win: &Win) {
    cancel_drag(win);
    // Not under a dialog of ours: the window and the button that opened it are still in use
    // until the dialog returns.
    if win.modal.get() {
        win.closing.set(true);
        close_dialog(win);
        // Again until it is gone: it may not be up yet, or have a second one over it.
        start_timer(win, DIALOG_TIMER, 100);
        return;
    }
    // Saved without asking for any icon: the window would not be there for the answer.
    let ask = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        stop_timer(win);
        state.asking = false;
        save(win, &mut state);
        state.asking = state.pending || state.model.as_ref().is_some_and(Model::has_typed);
        state.asking.then_some(state.top.keep)
    };
    let Some(keep) = ask else {
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(win.window) };
        return;
    };
    refresh(win);
    // SAFETY: our own window and control.
    unsafe {
        if IsIconic(win.window).as_bool() {
            let _ = ShowWindow(win.window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(win.window);
        let _ = SetFocus(Some(keep));
    }
}

pub(super) fn keep_editing(win: &Win) {
    {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return;
        };
        state.asking = false;
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(state.top.canvas)) };
    }
    // Closing stopped the timer: what was waiting to be saved or asked for still is.
    start_timer(win, TIMER, AUTOSAVE_MS);
    win.shared.kept.store(true, Ordering::SeqCst);
    post(win.window, APP_REFRESH, 0, 0);
}

/// Starts the download that is first in the queue, or ends the one that was cancelled.
pub(super) fn pump(win: &Win) {
    let Ok(mut state) = win.state.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    let Some(model) = &mut state.model else {
        return;
    };
    if let Some(running) = &state.download {
        if model.addons.stopping {
            running.cancelled.store(true, Ordering::SeqCst);
        }
        return;
    }
    let Some(addon) = model
        .addons
        .queue
        .first()
        .and_then(|i| model.addons.list.get(*i))
    else {
        return;
    };
    let id = addon.id;
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    let app = win.app.clone();
    let send = state.send.clone();
    let window = win.window.0 as isize;
    let thread = std::thread::spawn(move || {
        let tell = |work| {
            if send.send(work).is_ok() {
                post(HWND(window as *mut c_void), APP_WORK, 0, 0);
            }
        };
        // Not while a feature uses it.
        let result = crate::addons::claim_change(id).and_then(|_change| {
            app.download_addon(id, &flag, &mut |done, total| {
                tell(Work::Progress(done, total));
            })
        });
        tell(Work::Downloaded(result));
    });
    state.download = Some(Download { thread, cancelled });
}

/// Ends the download and waits until it has cleared up: no half file stays behind.
pub(super) fn stop_download(state: &mut State) {
    if let Some(running) = state.download.take() {
        running.cancelled.store(true, Ordering::SeqCst);
        if running.thread.join().is_err() {
            tracing::warn!("download thread failed");
        }
    }
}

/// Takes in what the threads sent. True when only the progress of a download moved.
pub(super) fn work(win: &Win) -> bool {
    let mut progress_only = true;
    let mut downloaded = false;
    let changed = {
        let Ok(mut state) = win.state.try_borrow_mut() else {
            return false;
        };
        let state = &mut *state;
        let mut changed = false;
        let mut redraw = false;
        while let Ok(done) = state.receive.try_recv() {
            if let Some(model) = &mut state.model {
                progress_only &= matches!(done, Work::Progress(..));
                match done {
                    Work::Progress(done, total) => model.addons.progress = (done, total),
                    Work::Downloaded(result) => {
                        if let Some(running) = state.download.take() {
                            // It has sent its last word.
                            let _ = running.thread.join();
                        }
                        model.addons.finished(result);
                        downloaded = true;
                        redraw = true;
                    }
                    Work::Apps(apps) => model.apps = apps,
                    Work::Options(options) => model.options = Some(options),
                    Work::Icon(what, old, answer) => {
                        let before = model.config().clone();
                        model.arrived(&what, &old, answer);
                        redraw = true;
                        changed |= *model.config() != before;
                    }
                    Work::Imported(key, answer) => {
                        model.own = win.app.own_icons();
                        redraw = true;
                        match answer {
                            Ok(name) => changed |= model.give_icon(&key, &name),
                            Err(error) => {
                                model.icon_errors.insert(key, error);
                            }
                        }
                    }
                }
            }
        }
        if changed {
            schedule(win, state);
        }
        changed || redraw
    };
    if changed {
        post(win.window, APP_REFRESH, 0, 0);
    }
    if downloaded {
        pump(win);
    }
    progress_only
}
