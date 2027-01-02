//! The Add-ons page: one row for each add-on. Downloads run one after the other. Nothing is
//! fetched, and no version is looked up, before a button is pressed. No window code.

use std::collections::HashMap;
use std::path::PathBuf;

use whirl_core::addons::{AddOn, Group, megabytes, present, remove, stray};

use crate::addons::{claim_change, fault, forget_fault};

use super::form::{Cmd, Item, Style, button};

/// Why a removal failed, with what the system said, without its error number.
fn not_removed(error: &std::io::Error) -> String {
    let said = error.to_string();
    let said = said.split(" (os error").next().unwrap_or_default();
    let said = said.trim_end_matches('.');
    // Only the system's own refusals have a number: ours already say what to do.
    let help = match error.raw_os_error() {
        Some(_) => " Close what uses it and try again.",
        None => "",
    };
    format!("It could not be removed: {said}.{help}")
}

const VULKAN: &str = "Needs a graphics card with Vulkan.";
const CISCO: &str = "OpenH264 Video Codec provided by Cisco Systems, Inc.";
const RIGHTS: &str = "Only download what you have the right to. Many sites, YouTube among them, \
                      forbid it in their terms.";

/// What the page knows. It outlives a reload of the settings file.
#[derive(Default)]
pub struct Addons {
    /// Whether the page can be reached.
    pub shown: bool,
    pub list: &'static [AddOn],
    pub dir: Option<PathBuf>,
    /// The version of each installed one, by id.
    installed: HashMap<&'static str, String>,
    /// Why nothing in the folder can be used.
    stray: Option<String>,
    /// Places in the list, to be downloaded. The first is being downloaded.
    pub queue: Vec<usize>,
    /// Bytes so far and in all, of the first.
    pub progress: (u64, u64),
    /// The first was cancelled and has not stopped yet.
    pub stopping: bool,
    errors: HashMap<usize, String>,
    /// What last happened, for a screen reader.
    pub said: String,
}

impl Addons {
    pub fn new(shown: bool, list: &'static [AddOn], dir: Option<PathBuf>) -> Self {
        let mut new = Self {
            shown,
            list,
            dir,
            ..Self::default()
        };
        new.scan();
        new
    }

    /// Looks at the folder again.
    pub fn scan(&mut self) {
        let Some(dir) = &self.dir else {
            return;
        };
        self.installed = self
            .list
            .iter()
            .filter_map(|a| Some((a.id, present(dir, self.list, a.id)?)))
            .collect();
        self.stray = stray(dir, self.list);
    }

    fn forget_fault(&self, i: usize) {
        if let (Some(dir), Some(addon)) = (&self.dir, self.list.get(i)) {
            forget_fault(dir, addon.id);
        }
    }

    /// Why an installed one cannot be used, as far as that is known.
    fn unusable(&self, addon: &AddOn) -> Option<String> {
        self.stray
            .clone()
            .or_else(|| fault(self.dir.as_deref()?, addon.id))
    }

    /// Downloads or updates, after what is waiting already.
    pub fn download(&mut self, i: usize) {
        let Some(addon) = self.list.get(i) else {
            return;
        };
        if self.queue.contains(&i) {
            return;
        }
        self.errors.remove(&i);
        self.forget_fault(i);
        if !self.queue.is_empty() {
            self.said = format!("{}: waiting", addon.name);
        } else {
            self.said = format!("{}: downloading", addon.name);
        }
        self.queue.push(i);
    }

    /// The button of a row: Cancel while it waits or loads, then Remove or Download.
    pub fn press(&mut self, i: usize) {
        match self.queue.iter().position(|q| *q == i) {
            // The one that loads goes when it has stopped.
            Some(0) => self.stopping = true,
            Some(at) => {
                self.queue.remove(at);
            }
            None if self.has(i) => self.remove(i),
            None => self.download(i),
        }
    }

    fn has(&self, i: usize) -> bool {
        self.list
            .get(i)
            .is_some_and(|a| self.installed.contains_key(a.id))
    }

    fn remove(&mut self, i: usize) {
        let Some(addon) = self.list.get(i) else {
            return;
        };
        let _change = match claim_change(addon.id) {
            Ok(change) => change,
            Err(why) => {
                self.said = format!("{}: {why}", addon.name);
                self.errors.insert(i, why);
                return;
            }
        };
        self.forget_fault(i);
        let (Some(dir), Some(addon)) = (&self.dir, self.list.get(i)) else {
            return;
        };
        let wanted: Vec<&str> = self
            .queue
            .iter()
            .filter_map(|q| self.list.get(*q).map(|a| a.id))
            .collect();
        match remove(dir, self.list, addon.id, &wanted) {
            Ok(()) => {
                self.errors.remove(&i);
                self.said = format!("{}: removed", addon.name);
            }
            Err(e) => {
                let why = not_removed(&e);
                self.said = format!("{}: {why}", addon.name);
                self.errors.insert(i, why);
            }
        }
        self.scan();
    }

    /// The first one has ended, well, badly or by Cancel.
    pub fn finished(&mut self, result: Result<(), String>) {
        if self.queue.is_empty() {
            return;
        }
        let i = self.queue.remove(0);
        let stopped = std::mem::take(&mut self.stopping);
        self.progress = (0, 0);
        self.scan();
        let name = self.list.get(i).map_or("", |a| a.name);
        self.said = match result {
            Ok(()) => format!("{name}: installed"),
            Err(_) if stopped => format!("{name}: cancelled"),
            Err(error) => {
                let said = format!("{name}: {error}");
                self.errors.insert(i, error);
                said
            }
        };
    }

    /// The line under a row's help, and whether it is an error.
    fn status(&self, i: usize, addon: &AddOn) -> (String, bool) {
        match self.queue.iter().position(|q| *q == i) {
            Some(0) if self.stopping => ("Stopping".to_owned(), false),
            Some(0) => {
                let (done, total) = self.progress;
                let total = if total == 0 { addon.size() } else { total };
                let text = format!("{} of {} MB", megabytes(done), megabytes(total));
                (text, false)
            }
            Some(_) => ("Waiting".to_owned(), false),
            None => match (self.errors.get(&i), self.installed.get(addon.id)) {
                (Some(error), _) => (error.clone(), true),
                (None, Some(version)) => match self.unusable(addon) {
                    Some(why) => (why, true),
                    None if version.is_empty() => ("Installed".to_owned(), false),
                    None => (format!("Installed, version {version}"), false),
                },
                (None, None) => (String::new(), false),
            },
        }
    }

    fn row(&self, out: &mut Vec<Item>, i: usize, addon: &AddOn) {
        let name = addon.name;
        // Nothing for this processor: only the reason, and no button.
        if addon.files.is_empty() {
            out.push(Item::Title {
                name: name.to_owned(),
                size: String::new(),
            });
            out.push(Item::Hint(addon.help.to_owned()));
            return;
        }
        let size = megabytes(addon.size());
        out.push(Item::Title {
            name: name.to_owned(),
            size: format!("{size} MB"),
        });
        // The buttons are on the line of the name, above all that changes. They are named in full; only the first word is drawn.
        let queued = self.queue.contains(&i);
        if addon.updates() {
            let mut update = button(Cmd::AddonUpdate(i), format!("Update {name}"));
            if let Item::Button { style, .. } = &mut update {
                *style = Style::Row(!queued && self.has(i));
            }
            out.push(update);
        }
        let word = if queued {
            "Cancel"
        } else if self.has(i) {
            "Remove"
        } else {
            "Download"
        };
        let mut main = button(Cmd::Addon(i), format!("{word} {name}"));
        if let Item::Button { style, enabled, .. } = &mut main {
            *style = Style::Row(true);
            *enabled = !(self.stopping && self.queue.first() == Some(&i));
        }
        out.push(main);
        out.push(Item::Hint(format!("{} {}", addon.help, addon.credit)));
        let (text, error) = self.status(i, addon);
        out.push(Item::Status { text, error });
        // Names the bar for screen readers.
        out.push(Item::Label(format!("Progress of {name}").into()));
        let loading = self.queue.first() == Some(&i);
        let (done, total) = self.progress;
        let permille = if loading && total > 0 {
            (done.min(total) * 1000 / total) as u16
        } else {
            0
        };
        out.push(Item::Progress {
            permille,
            shown: loading,
        });
    }

    pub fn items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for (group, heading, note) in [
            (Group::Codec, "Video formats", CISCO),
            (Group::Upscaling, "Image upscaling", VULKAN),
            (Group::Video, "Video download", RIGHTS),
        ] {
            // A system offers only what it can use.
            if !self.list.iter().any(|addon| addon.group == group) {
                continue;
            }
            out.push(Item::Heading(heading.to_owned()));
            for (i, addon) in self.list.iter().enumerate() {
                if addon.group == group {
                    self.row(&mut out, i, addon);
                }
            }
            out.push(Item::Hint(note.to_owned()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_removal_says_what_the_system_said() {
        let ours = std::io::Error::other("It is a link. Delete the link and try again.");
        assert_eq!(
            not_removed(&ours),
            "It could not be removed: It is a link. Delete the link and try again."
        );
        // 5 is a system error everywhere, each with its own words.
        let theirs = not_removed(&std::io::Error::from_raw_os_error(5));
        assert!(!theirs.contains("os error"), "{theirs}");
        assert!(
            theirs.ends_with(". Close what uses it and try again."),
            "{theirs}"
        );
    }
}
