//! The item in the tray and its menu, over D-Bus: `StatusNotifierItem` and `dbusmenu`. A desktop
//! without a tray has no watcher for it; Whirl then runs without the item.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use whirl_render::{Colours, Order, Rect, Renderer};
use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Structure, Value};

const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/MenuBar";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    Undo,
    Cancel,
    Settings,
    Quit,
}

#[derive(Default)]
struct Shown {
    tooltip: String,
    converting: bool,
    undo: bool,
    revision: u32,
}

/// What the item and its menu show, and the bus they are on.
#[derive(Clone, Default)]
pub struct Tray {
    shown: Arc<Mutex<Shown>>,
    bus: Arc<Mutex<Option<Connection>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type Chosen = Arc<dyn Fn(Command) + Send + Sync>;
type Properties = HashMap<String, Value<'static>>;
type Layout = (i32, Properties, Vec<Value<'static>>);
type Pixels = Vec<(i32, i32, Vec<u8>)>;
/// Icon name, pictures, title, text.
type ToolTip = (String, Pixels, String, String);

/// The entries: number, words, what it does, shown.
fn entries(shown: &Shown) -> [(i32, &'static str, Option<Command>, bool); 5] {
    [
        (1, "Open Whirl", Some(Command::Open), true),
        (2, "Undo last conversion", Some(Command::Undo), shown.undo),
        (
            3,
            "Cancel conversion",
            Some(Command::Cancel),
            shown.converting,
        ),
        (4, "Settings", Some(Command::Settings), true),
        (5, "Quit", Some(Command::Quit), true),
    ]
}

fn properties(label: &str, enabled: bool, visible: bool) -> Properties {
    HashMap::from([
        ("label".to_owned(), Value::from(label.to_owned())),
        ("enabled".to_owned(), Value::from(enabled)),
        ("visible".to_owned(), Value::from(visible)),
    ])
}

struct Item {
    shown: Arc<Mutex<Shown>>,
    pixels: Vec<(i32, i32, Vec<u8>)>,
    chosen: Chosen,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "whirl"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "Whirl"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        self.pixels.clone()
    }
    #[zbus(property, name = "ToolTip")]
    fn tool_tip(&self) -> ToolTip {
        let text = lock(&self.shown).tooltip.clone();
        (String::new(), Vec::new(), text, String::new())
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        ObjectPath::from_static_str_unchecked(MENU_PATH).into()
    }
    fn activate(&self, _x: i32, _y: i32) {
        (self.chosen)(Command::Open);
    }
}

struct Menu {
    shown: Arc<Mutex<Shown>>,
    chosen: Chosen,
}

impl Menu {
    fn properties_of(&self, id: i32) -> Properties {
        let shown = lock(&self.shown);
        entries(&shown)
            .into_iter()
            .find(|entry| entry.0 == id)
            .map_or_else(
                || HashMap::from([("children-display".to_owned(), Value::from("submenu"))]),
                |(_, label, command, visible)| properties(label, command.is_some(), visible),
            )
    }

    fn click(&self, id: i32, event: &str) {
        if event != "clicked" {
            return;
        }
        let command = entries(&lock(&self.shown))
            .into_iter()
            .find(|entry| entry.0 == id)
            .and_then(|entry| entry.2);
        if let Some(command) = command {
            (self.chosen)(command);
        }
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, Layout) {
        let children = if parent_id == 0 {
            let shown = lock(&self.shown);
            entries(&shown)
                .into_iter()
                .map(|(id, label, command, visible)| {
                    let entry: Layout = (
                        id,
                        properties(label, command.is_some(), visible),
                        Vec::new(),
                    );
                    Value::from(Structure::from(entry))
                })
                .collect()
        } else {
            Vec::new()
        };
        let revision = lock(&self.shown).revision;
        (
            revision,
            (parent_id, self.properties_of(parent_id), children),
        )
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, Properties)> {
        ids.into_iter()
            .map(|id| (id, self.properties_of(id)))
            .collect()
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        self.click(id, &event_id);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event, _, _) in events {
            self.click(id, &event);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }
}

/// The picture of the item, as the protocol wants it: ARGB, the high byte first.
fn picture() -> Vec<(i32, i32, Vec<u8>)> {
    const SIDE: u32 = 22;
    let white = Colours::slate().text;
    let Some(surface) = Renderer::without_fonts().glyph("lib:dial", SIDE, white, false) else {
        return Vec::new();
    };
    let mut bytes = vec![0; (SIDE * SIDE * 4) as usize];
    let all = Rect {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    };
    if !surface.copy_to(&mut bytes, SIDE as usize * 4, Order::Rgba, all) {
        return Vec::new();
    }
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    vec![(SIDE as i32, SIDE as i32, bytes)]
}

fn item_name() -> String {
    format!("{ITEM}-{}-1", std::process::id())
}

/// Tells the tray of the item, where there is a tray.
fn register(bus: &Connection) {
    let told = bus.call_method(
        Some(WATCHER),
        "/StatusNotifierWatcher",
        Some(WATCHER),
        "RegisterStatusNotifierItem",
        &(item_name().as_str(),),
    );
    match told {
        Ok(_) => tracing::info!("tray registered"),
        Err(_) => tracing::info!("no tray"),
    }
}

impl Tray {
    /// Puts the item into the tray. Without one, Whirl goes on and says so in the log.
    pub fn start(&self, chosen: impl Fn(Command) + Send + Sync + 'static) {
        let Ok(bus) = self.connect(Arc::new(chosen)) else {
            tracing::info!("no tray");
            return;
        };
        *lock(&self.bus) = Some(bus.clone());
        // Listening before the first try, so that a tray that comes in between is not missed.
        let owners = DBusProxy::new(&bus)
            .and_then(|dbus| dbus.receive_name_owner_changed_with_args(&[(0, WATCHER)]));
        register(&bus);
        let Ok(owners) = owners else {
            return;
        };
        // A tray may start after Whirl, or start again.
        thread::spawn(move || {
            for change in owners {
                if change.args().is_ok_and(|args| args.new_owner().is_some()) {
                    register(&bus);
                }
            }
        });
    }

    fn connect(&self, chosen: Chosen) -> zbus::Result<Connection> {
        let bus = Connection::session()?;
        let item = Item {
            shown: Arc::clone(&self.shown),
            pixels: picture(),
            chosen: Arc::clone(&chosen),
        };
        let menu = Menu {
            shown: Arc::clone(&self.shown),
            chosen,
        };
        bus.object_server().at(ITEM_PATH, item)?;
        bus.object_server().at(MENU_PATH, menu)?;
        bus.request_name(item_name().as_str())?;
        Ok(bus)
    }

    fn change(&self, change: impl FnOnce(&mut Shown)) {
        let revision = {
            let mut shown = lock(&self.shown);
            change(&mut shown);
            shown.revision += 1;
            shown.revision
        };
        if let Some(bus) = lock(&self.bus).as_ref() {
            // A tray that has gone misses the news, which changes nothing.
            let none = None::<&str>;
            let _ = bus.emit_signal(none, MENU_PATH, MENU, "LayoutUpdated", &(revision, 0i32));
            let _ = bus.emit_signal(none, ITEM_PATH, ITEM, "NewToolTip", &());
        }
    }

    pub fn set_tooltip(&self, text: &str) {
        self.change(|shown| shown.tooltip = text.to_owned());
    }

    pub fn set_converting(&self, converting: bool) {
        self.change(|shown| shown.converting = converting);
    }

    pub fn set_undo(&self, available: bool) {
        self.change(|shown| shown.undo = available);
    }
}
