//! One wheel of the page. No `unsafe` here.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use whirl_app::look::{self, Colours};
use whirl_app::swipe::Swipe;
use whirl_app::view::{Effect, Input, TimerId, View};
use whirl_core::config::{IconWeight, Look};
use whirl_core::convert::{Menu, extension};
use whirl_core::defaults::defaults;
use whirl_core::geometry::{C, page_marks};
use whirl_core::view::{
    Context, ItemRef, Mode, Note, Session, WheelModel, add_windows, config_session, convert_session,
};
use whirl_core::wheel_state::{Key, current, marks};
use whirl_render::{Renderer, Surface};

/// What the converter offers for some kinds of files, as it says it on Windows. The web build has
/// no converter, so its answers are kept here; a test holds them against the real one.
const MENUS: &str = include_str!("menus.json");
/// As the app refuses.
const MAX_FILES: usize = 200;
const NO_FORMAT: &str = "No shared format";
const UNKNOWN: &str = "This demo knows JPG, PNG, PDF and MP4";
/// The time to the next picture of a movement.
const FRAME: Duration = Duration::from_millis(16);
const TIMERS: [TimerId; 4] = [TimerId::Dwell, TimerId::Hold, TimerId::Idle, TimerId::Note];

/// Which wheel this is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The one the shortcut opens.
    Everyday,
    /// The one a dragged file opens.
    Files,
}

pub struct Wheel {
    kind: Kind,
    /// The kind it was made as.
    born: Kind,
    /// The look the page chose, and how many places the shortcut's wheel has.
    look: Look,
    places: Option<usize>,
    view: View,
    renderer: Renderer,
    surface: Option<Surface>,
    session: Option<Session>,
    timers: [Option<Instant>; 4],
    frame: Option<Instant>,
    animate: bool,
    next: u32,
    /// The names of the files of a files wheel.
    files: Vec<String>,
    swipe: Swipe,
    /// What could hold an item is down: the pointer's button, and Enter.
    down: (bool, bool),
    /// What was taken and not yet told to the page: id and label.
    pick: Option<(String, String)>,
    said: String,
    dirty: bool,
    /// The last picture, RGBA, not premultiplied.
    pixels: Vec<u8>,
}

/// The kinds of `names` as the menus are keyed, such as `jpg+pdf*`: `*` is more than one file.
/// `None` for a name without an ending.
fn key(names: &[String]) -> Option<String> {
    let kinds = names
        .iter()
        .map(|name| {
            extension(name).map(|ext| {
                let ext = ext.to_ascii_lowercase();
                match ext.as_str() {
                    "jpeg" | "jpe" | "jfif" => "jpg".to_owned(),
                    _ => ext,
                }
            })
        })
        .collect::<Option<BTreeSet<_>>>()?;
    let many = if names.len() > 1 { "*" } else { "" };
    let kinds: Vec<_> = kinds.into_iter().collect();
    Some(format!("{}{many}", kinds.join("+")))
}

fn menu(key: &str) -> Option<Menu> {
    let mut all: BTreeMap<String, Value> = serde_json::from_str(MENUS).ok()?;
    serde_json::from_value(all.remove(key)?).ok()
}

fn bare(session: u32, title: &str, note: Option<&str>) -> Session {
    Session {
        model: WheelModel {
            session,
            mode: Mode::Hotkey,
            title: title.to_owned(),
            waiting: note.is_none(),
            sets: Vec::new(),
            active_set: 0,
            note: note.map(|text| Note {
                text: text.to_owned(),
            }),
            loading: None,
        },
        actions: Default::default(),
        files: Vec::new(),
        selection: None,
    }
}

/// Where an item is, such as `convert/0/2`.
fn place(item: &ItemRef) -> String {
    let mut place = format!("{}/{}", item.set, item.slot);
    for part in [item.child, item.sub].into_iter().flatten() {
        place.push_str(&format!("/{part}"));
    }
    place
}

impl Wheel {
    /// A wheel drawn with these two font files, open: the wheel's, and that of its notes.
    pub fn new(kind: Kind, mono: Vec<u8>, ui: Vec<u8>, now: Instant) -> Self {
        let mut wheel = Self {
            kind,
            born: kind,
            look: defaults().look(),
            places: None,
            view: View::default(),
            renderer: Renderer::with_font_data(mono, ui),
            surface: None,
            session: None,
            timers: [None; 4],
            frame: None,
            animate: true,
            next: 0,
            files: Vec::new(),
            swipe: Swipe::default(),
            down: (false, false),
            pick: None,
            said: String::new(),
            dirty: true,
            pixels: Vec::new(),
        };
        wheel.renderer.set_look(&wheel.look);
        wheel.reset(now);
        wheel
    }

    fn is_open(&self) -> bool {
        self.view.model_session().is_some()
    }

    fn close(&mut self) {
        self.view = View::default();
        self.timers = [None; 4];
        self.frame = None;
        self.down = (false, false);
        self.dirty = true;
    }

    /// A new session: the wheel as it opens.
    fn reset(&mut self, now: Instant) {
        self.close();
        self.next += 1;
        let session = match self.kind {
            Kind::Everyday => {
                let mut cfg = defaults();
                // The first set cut to the places asked for, or filled from the others.
                if let Some(places) = self.places {
                    let spare: Vec<_> = cfg
                        .sets
                        .iter()
                        .skip(1)
                        .flat_map(|s| s.slots.clone())
                        .collect();
                    if let Some(first) = cfg.sets.first_mut() {
                        first.slots.extend(spare);
                        first.slots.truncate(places);
                    }
                }
                config_session(&cfg, Context::Everyday, self.next, Mode::Hotkey)
            }
            Kind::Files => self.converter(),
        };
        self.open_session(session, now);
    }

    fn open_session(&mut self, session: Session, now: Instant) {
        let model = session.model.clone();
        self.session = Some(session);
        self.handle(Input::Model(model), now);
    }

    /// The converter's wheel for the files held, by the app's rules for refusing them.
    fn converter(&self) -> Session {
        let title = match self.files.as_slice() {
            // As the app's drag wheel says before it has them.
            [] => return bare(self.next, "Waiting", None),
            [one] => one.clone(),
            many => format!("{} files", many.len()),
        };
        let refused = |text| bare(self.next, "Whirl", Some(text));
        if self.files.len() > MAX_FILES {
            return refused("Too many files at once");
        }
        let Some(key) = key(&self.files) else {
            return refused(NO_FORMAT);
        };
        match menu(&key) {
            Some(menu) if !menu.pages.is_empty() => {
                convert_session(&menu, title, self.next, Mode::Hotkey)
            }
            Some(_) => refused(NO_FORMAT),
            None => refused(UNKNOWN),
        }
    }

    fn handle(&mut self, input: Input, now: Instant) {
        for effect in self.view.handle(input, now) {
            self.carry_out(effect, now);
        }
    }

    /// What the page calls an item: for the shortcut's wheel the id the default config gives it,
    /// its label in lowercase with dashes, else its place, such as `convert/0/2`.
    fn name(&self, item: &ItemRef, label: &str) -> String {
        match self.kind {
            Kind::Everyday => label.to_ascii_lowercase().replace(' ', "-"),
            Kind::Files => place(item),
        }
    }

    /// Takes `item`, as a run of it would: the page is told, and the wheel closes.
    fn take(&mut self, item: &ItemRef) {
        let label = self.view.state.model.as_ref().and_then(|model| {
            let set = model.sets.iter().find(|set| set.id == item.set)?;
            let mut at = set.slots.get(usize::from(item.slot))?.as_ref()?;
            for part in [item.child, item.sub].into_iter().flatten() {
                at = at.children.as_ref()?.get(usize::from(part))?;
            }
            Some(at.label.clone())
        });
        if let Some(label) = label {
            self.pick = Some((self.name(item, &label), label));
        }
        self.close();
    }

    fn carry_out(&mut self, effect: Effect, now: Instant) {
        match effect {
            Effect::Draw => self.dirty = true,
            Effect::StartTimer(timer, ms) => {
                self.set_timer(timer, Some(now + Duration::from_millis(ms.into())));
            }
            Effect::StopTimer(timer) => self.set_timer(timer, None),
            Effect::Then(after) => self.handle(Input::Then(after), now),
            Effect::Run { item, .. } => self.take(&item),
            Effect::Held { item, .. } => {
                if self.down.0 || self.down.1 {
                    self.take(&item);
                } else {
                    self.handle(Input::Release, now);
                }
            }
            // The one window there is to show: this page.
            Effect::Children { session, item } => {
                let windows = [(1, "browser.exe".to_owned(), "Whirl".to_owned())];
                let items = self
                    .session
                    .as_mut()
                    .and_then(|open| add_windows(open, &item, &windows).ok());
                if let Some(items) = items {
                    let input = Input::Children {
                        session,
                        item_ref: item,
                        items,
                    };
                    self.handle(input, now);
                }
            }
            Effect::Announce(said) => self.said = said,
            Effect::Close(_) => self.close(),
            // Nothing runs, converts or takes the keyboard here.
            Effect::Hold { .. }
            | Effect::CancelHold
            | Effect::CancelConvert
            | Effect::Hush
            | Effect::Undo
            | Effect::RingOpened(_)
            | Effect::DropKept(_)
            | Effect::Blur
            | Effect::WatchEscape(_) => {}
        }
    }

    fn set_timer(&mut self, timer: TimerId, at: Option<Instant>) {
        if let Some(i) = TIMERS.iter().position(|&t| t == timer) {
            self.timers[i] = at;
        }
    }

    /// Carries out what is due, and returns how long until the next thing is.
    pub fn tick(&mut self, now: Instant) -> Option<Duration> {
        let past = |at: Option<Instant>| at.is_some_and(|at| at <= now);
        if past(self.frame) {
            self.frame = None;
            self.handle(Input::Tick, now);
        }
        for (i, timer) in TIMERS.into_iter().enumerate() {
            if past(self.timers[i]) {
                self.timers[i] = None;
                self.handle(Input::Timer(timer), now);
            }
        }
        self.timers
            .into_iter()
            .chain([self.frame])
            .flatten()
            .min()
            .map(|at| at.saturating_duration_since(now))
    }

    /// The picture, `size` pixels square, as RGBA that is not premultiplied. `None` when it is
    /// what it was, or `size` cannot be drawn.
    pub fn draw(&mut self, size: u32, now: Instant) -> Option<&[u8]> {
        if self.surface.as_ref().is_none_or(|s| s.size() != size) {
            self.surface = Some(Surface::new(size)?);
            self.dirty = true;
        }
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let surface = self.surface.as_mut()?;
        self.pixels.clear();
        match self.view.picture(now, self.animate) {
            Some((frame, moves)) => {
                self.renderer
                    .draw(surface, &self.view.state, frame, &Colours::slate());
                if moves {
                    self.frame.get_or_insert(now + FRAME);
                }
                for pixel in surface.pixmap()?.pixels() {
                    let c = pixel.demultiply();
                    self.pixels
                        .extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
                }
            }
            // Closed: nothing is there.
            None => {
                surface.trim();
                self.pixels.resize(size as usize * size as usize * 4, 0);
            }
        }
        Some(&self.pixels)
    }

    /// The surface the last picture was drawn on, for a file of it.
    pub fn surface(&self) -> Option<&Surface> {
        self.surface.as_ref()
    }

    /// The same session once more, on page `set`, with no ring open.
    fn show_page(&mut self, set: usize, now: Instant) {
        if let Some(mut model) = self.view.state.model.clone() {
            model.active_set = u8::try_from(set).unwrap_or_default();
            self.handle(Input::Model(model), now);
        }
    }

    /// One thing the page says, as `{"t": "...", ...}`. True when a swipe was the wheel's, or
    /// anything else was understood.
    pub fn command(&mut self, command: &Value, now: Instant) -> bool {
        let number = |name: &str| command[name].as_f64().filter(|v| v.is_finite());
        let point = || Some((number("x")? as f32, number("y")? as f32));
        let index = || command["index"].as_u64().map(|i| i as usize);
        let flag = |name: &str| command[name].as_bool().unwrap_or_default();
        let key = || match command["key"].as_str()? {
            "Escape" => Some(Key::Escape),
            "Enter" => Some(Key::Enter),
            "ArrowLeft" => Some(Key::Left),
            "ArrowRight" => Some(Key::Right),
            "ArrowUp" => Some(Key::Up),
            "ArrowDown" => Some(Key::Down),
            "PageUp" => Some(Key::PageUp),
            "PageDown" => Some(Key::PageDown),
            "Backspace" => Some(Key::Backspace),
            _ => None,
        };
        match command["t"].as_str().unwrap_or_default() {
            "reset" => {
                self.files.clear();
                self.reset(now);
            }
            "close" => self.close(),
            "home" => {
                self.kind = self.born;
                self.files.clear();
                self.reset(now);
            }
            "look" => {
                if let Some(icon) = command["icon"].as_u64() {
                    self.look.icon_size = u16::try_from(icon.clamp(75, 150)).unwrap_or(100);
                }
                if command["weight"].is_string() {
                    self.look.icon_weight = IconWeight::from(command["weight"].clone());
                }
                self.renderer.set_look(&self.look);
                self.dirty = true;
                if let Some(places) = command["places"].as_u64() {
                    self.places = usize::try_from(places.clamp(4, 10)).ok();
                    self.reset(now);
                }
            }
            "animate" => self.animate = flag("on"),
            "files" => {
                let Some(files) = command["files"].as_array() else {
                    return false;
                };
                self.files = files
                    .iter()
                    .filter_map(|f| f["name"].as_str().map(str::to_owned))
                    .collect();
                self.kind = Kind::Files;
                self.reset(now);
            }
            // The wheel on one of its sets, with no ring open.
            "open" => {
                let Some(set) = index() else {
                    return false;
                };
                if !self.is_open() {
                    self.reset(now);
                }
                let sets = self.view.state.model.as_ref().map_or(0, |m| m.sets.len());
                if set >= sets {
                    return false;
                }
                self.show_page(set, now);
            }
            "page" => {
                let Some(mark) = index().and_then(|i| page_marks(marks(&self.view.state)).nth(i))
                else {
                    return false;
                };
                // As a pointer that rests on the dot until it turns, and leaves.
                let (x, y) = (mark.0 as f32, mark.1 as f32);
                self.handle(Input::Pointer { x, y }, now);
                self.set_timer(TimerId::Dwell, None);
                self.handle(Input::Timer(TimerId::Dwell), now);
                self.handle(Input::Left, now);
            }
            // Closed, there is nothing for the rest to act on.
            _ if !self.is_open() => return false,
            "pointer" => {
                let Some((x, y)) = point() else {
                    return false;
                };
                self.handle(Input::Pointer { x, y }, now);
            }
            "left" => self.handle(Input::Left, now),
            "press" => {
                let Some((x, y)) = point() else {
                    return false;
                };
                self.down.0 = true;
                self.handle(Input::Press { x, y }, now);
            }
            "release" => {
                self.down.0 = false;
                self.handle(Input::Release, now);
            }
            "secondary" => self.handle(Input::Secondary, now),
            "focus" => self.handle(Input::Focus(flag("on")), now),
            "drop" => {
                let Some((x, y)) = point() else {
                    return false;
                };
                self.handle(Input::Dropped { x, y }, now);
            }
            "swipe" => {
                let (Some((x, y)), Some(notches)) = (point(), number("notches")) else {
                    return false;
                };
                // Only on the ring or the hub.
                let far = (f64::from(x) - C).hypot(f64::from(y) - C);
                if far > look::reach(self.view.state.ring.is_some()) {
                    return false;
                }
                if let Some(delta) = self.swipe.add(notches, now) {
                    self.handle(Input::Scroll(delta), now);
                }
            }
            "key" => {
                let repeat = flag("repeat");
                if let Some(key) = key() {
                    self.down.1 |= key == Key::Enter;
                    self.handle(Input::Key { key, repeat }, now);
                } else {
                    let mut chars = command["key"].as_str().unwrap_or_default().chars();
                    let (Some(char), None) = (chars.next(), chars.next()) else {
                        return false;
                    };
                    self.handle(Input::Typed { char, repeat }, now);
                }
            }
            "keyup" => {
                let Some(key) = key() else {
                    return false;
                };
                if key == Key::Enter {
                    self.down.1 = false;
                }
                self.handle(Input::KeyUp(key), now);
            }
            _ => return false,
        }
        true
    }

    /// What the page may want to know. A pick is told once.
    pub fn state(&mut self) -> String {
        let state = &self.view.state;
        let pages = state.model.as_ref().map_or(0, |m| m.sets.len());
        let selected = current(state)
            .map(|s| json!({"id": self.name(&s.item_ref, &s.item.label), "label": s.item.label}));
        let level = match (state.ring, state.sub) {
            (None, _) => 0,
            (Some(_), None) => 1,
            (Some(_), Some(_)) => 2,
        };
        let page = state.set;
        // The pieces on screen, each `[layer, a0, a1, r0, r1, colour, selected]`: angles in
        // degrees from up, clockwise. The page's model is built from them.
        let sectors: Vec<Value> = if self.view.model_session().is_some() {
            let (slots, kids) = look::sectors(state);
            let slots = slots.iter().map(|d| (0, d));
            slots
                .chain(kids.iter().map(|d| (1, d)))
                .map(|(layer, d)| json!([layer, d.a.0, d.a.1, d.r.0, d.r.1, d.hue, d.selected]))
                .collect()
        } else {
            Vec::new()
        };
        json!({
            "open": self.is_open(),
            "page": page,
            "pages": pages,
            "selected": selected,
            "level": level,
            "sectors": sectors,
            "announcement": self.said,
            "pick": self.pick.take().map(|(id, label)| json!({"id": id, "label": label})),
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests;
