//! The wheel in the middle of the window: what the pointer does on it, what is dragged from it,
//! onto it and from other programs. The rules are the shared ones; here are the events.

use whirl_app::settings_ui::drag::{Carried, Drag, Rest, SLOP};
use whirl_app::settings_ui::form::Tile;
use whirl_app::settings_ui::wheel::{self, Target};
use whirl_core::config::Look;
use whirl_core::view::{Context, Mode, WheelModel, config_session};
use whirl_render::EditorWheel;
use x11rb::protocol::xkb::{self, ConnectionExt as _};

use super::*;

/// How often items that slide are drawn again.
const FRAME: Duration = Duration::from_millis(15);
/// The version of XDND.
const XDND: u32 = 5;

/// What the editor keeps between two events.
#[derive(Default)]
pub(super) struct Editing {
    pub wheel: EditorWheel,
    /// The picture of the "Look" group, and what it was drawn from.
    pub preview: Option<(Look, WheelModel, u32, Pixmap)>,
    /// Its own, so that the look does not change the editor's words and icons.
    looks: Option<Renderer>,
    drag: Option<Drag>,
    /// The words that follow the pointer, and where it is.
    pub ghost: Option<(String, (i32, i32))>,
    pub rest_at: Option<Instant>,
    pub frame_at: Option<Instant>,
    /// The key that is held down, so that its repeats can be told from presses.
    pub down: Option<u8>,
    outside: Outside,
}

/// A drag from another program that is over the window.
#[derive(Default)]
struct Outside {
    source: Window,
    asked: bool,
    /// What it carries, once that has arrived.
    carried: Option<Vec<String>>,
    /// Let go before what it carries arrived.
    released: bool,
    at: (i32, i32),
}

/// Lets the window take drops, and asks the server to tell a held key from one pressed again.
pub(super) fn prepare(conn: &RustConnection, window: Window, atoms: &Atoms) -> R<()> {
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.XdndAware,
        AtomEnum::ATOM,
        &[XDND],
    )?;
    // 0x100: the core keyboard.
    let detect = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
    let none = xkb::BoolCtrl::from(0u32);
    let _ = conn
        .xkb_per_client_flags(0x100, detect, detect, none, none, none)?
        .reply();
    Ok(())
}

/// What the names of a dropped list are to the shared code: paths and web addresses.
fn dropped_names(list: &str) -> Vec<String> {
    files::addresses(list)
        .into_iter()
        .map(|address| match files::file_path(address) {
            Some(path) => path.to_string_lossy().into_owned(),
            None => address.to_owned(),
        })
        .collect()
}

impl Win {
    /// Draws the preview again if the General page shows one and the look or the wheel changed.
    pub(super) fn draw_preview(&mut self, panel: i32) {
        let shown = self.view.panel.iter().any(|i| matches!(i, Item::Preview));
        let Some(config) = self.session.editing().filter(|_| shown) else {
            self.editing.preview = None;
            self.editing.looks = None;
            return;
        };
        let look = config.look();
        // As wide as the layout makes the preview, times the size that is chosen.
        let inner = panel - (34.0 * self.scale).round() as i32;
        let width = inner.min((layout::PREVIEW as f32 * self.scale).round() as i32);
        let width = width.max(1) as u32;
        let model = config_session(&config, Context::Everyday, 0, Mode::Hotkey).model;
        if self
            .editing
            .preview
            .as_ref()
            .is_some_and(|(l, m, w, _)| *l == look && *m == model && *w == width)
        {
            return;
        }
        let renderer = self.editing.looks.get_or_insert_with(|| {
            let mut renderer = Renderer::new();
            renderer.own_dir = files::icons();
            renderer.pictures_dir = files::icons();
            renderer
        });
        let picture = renderer.look_preview(model.clone(), &look, width, &Colours::slate());
        self.editing.preview = picture
            .and_then(|s| s.pixmap().cloned())
            .map(|picture| (look, model, width, picture));
    }

    /// Where the control of `column` that `of` picks is in the window.
    fn control(&self, column: usize, of: impl Fn(&Item) -> bool) -> Option<Rect> {
        let area = self.area(column);
        let items = self.items(column);
        let place = self.columns[column]
            .places
            .iter()
            .find(|p| p.shown && !p.beside && items.get(p.item).is_some_and(&of))?;
        Some(Rect {
            x: place.rect.x + area.x,
            y: place.rect.y + area.y - self.widgets[column].scroll(),
            ..place.rect
        })
    }

    /// What is under the pointer.
    fn under(&self, at: (i32, i32), carried: Option<Carried>) -> Option<Target> {
        if !self.view.wheels {
            return None;
        }
        let bin = self.control(1, |i| matches!(i, Item::Button { cmd: Cmd::Bin, .. }));
        wheel::under(self.session.model()?, at, self.frame.canvas, bin, carried)
    }

    /// The button went down on the wheel. `false`: the point is not on it.
    pub(super) fn press_canvas(&mut self, at: (i32, i32)) -> bool {
        let canvas = self.frame.canvas;
        if !self.view.wheels || !inside(canvas, at.0, at.1) {
            return false;
        }
        self.blur();
        self.zone = Zone::Wheel;
        let Some(model) = self.session.model() else {
            return true;
        };
        let target = wheel::hit(model, at.0 - canvas.x, at.1 - canvas.y, canvas.w);
        let (drag, effects) = self.session.press_wheel(target, at);
        self.editing.drag = drag;
        self.perform(effects);
        true
    }

    /// The button went down on a new item of the row, which may be dragged from there.
    pub(super) fn press_tile(&mut self, tile: Tile, at: (i32, i32)) {
        self.editing.drag = Some(Drag::new(Carried::New(tile), at));
    }

    /// The pointer moved. `false` when nothing is held.
    pub(super) fn drag_to(&mut self, at: (i32, i32)) -> bool {
        let Some(mut drag) = self.editing.drag else {
            return false;
        };
        let over = self.under(at, Some(drag.what));
        let slop = (SLOP as f32 * self.scale).round() as i32;
        let Some(model) = self.session.model() else {
            return true;
        };
        if let Some(moved) = drag.moved(at, over, slop, model) {
            match moved.rest {
                Rest::Keep => {}
                Rest::Stop => self.editing.rest_at = None,
                Rest::Start(ms) => {
                    self.editing.rest_at = Some(Instant::now() + Duration::from_millis(ms.into()));
                }
            }
            self.editing.ghost = Some((moved.ghost, at));
            self.editing.drag = Some(drag);
            self.stale = true;
        }
        true
    }

    /// Ends a drag without doing anything. `false` when there is none.
    pub(super) fn cancel_drag(&mut self) -> bool {
        self.editing.ghost = None;
        self.editing.rest_at = None;
        let was = self.editing.drag.take().is_some();
        self.stale |= was;
        was
    }

    /// The button came up. `false` when nothing was held.
    pub(super) fn drop_drag(&mut self, at: (i32, i32)) -> bool {
        let Some(drag) = self.editing.drag else {
            return false;
        };
        let over = self.under(at, Some(drag.what));
        self.cancel_drag();
        let effects = self.session.released(drag, over);
        self.perform(effects);
        true
    }

    /// The drawing of the wheel follows the session.
    pub(super) fn draw_wheel_again(&mut self) {
        let side = u32::try_from(self.frame.canvas.w).unwrap_or(0);
        self.editing.wheel.update(
            self.session.model().filter(|_| self.view.wheels),
            self.editing.drag.as_ref(),
            side,
            true,
        );
    }

    pub(super) fn wheel_timers(&mut self, now: Instant) {
        if self.editing.rest_at.is_some_and(|at| at <= now) {
            self.editing.rest_at = None;
            if let Some(drag) = self.editing.drag {
                let effects = self.session.rest(&drag);
                self.perform(effects);
            }
        }
        if self.editing.frame_at.is_some_and(|at| at <= now) {
            self.editing.frame_at = None;
            self.dirty = true;
        }
    }

    /// The wheel was painted: while its items slide, another frame is due.
    pub(super) fn next_frame(&mut self) {
        self.editing.frame_at = self.editing.wheel.moving().then(|| Instant::now() + FRAME);
    }

    fn answer(&self, kind: Atom, data: [u32; 5]) {
        let to = self.editing.outside.source;
        let message = ClientMessageEvent::new(32, to, kind, data);
        let _ = self
            .conn
            .send_event(false, to, EventMask::NO_EVENT, message);
    }

    /// Whether a drop at the pointer would be taken: on the wheel, or on the icon button.
    fn takes(&self, at: (i32, i32)) -> bool {
        let icon = self.control(2, |i| {
            matches!(
                i,
                Item::Button {
                    cmd: Cmd::Icons,
                    ..
                }
            )
        });
        self.under(at, None).is_some_and(|t| t.dest().is_some())
            || icon.is_some_and(|r| inside(r, at.0, at.1))
    }

    /// The XDND messages.
    pub(super) fn xdnd(&mut self, e: &ClientMessageEvent) {
        let a = &self.atoms;
        let (enter, position, leave, drop) = (a.XdndEnter, a.XdndPosition, a.XdndLeave, a.XdndDrop);
        let (status, copy) = (a.XdndStatus, a.XdndActionCopy);
        let (selection, list, into) = (a.XdndSelection, a.URI_LIST, a.WHIRL_DROP);
        if e.format != 32 {
            return;
        }
        let data = e.data.as_data32();
        if e.type_ == enter {
            self.editing.outside = Outside {
                source: data[0],
                ..Outside::default()
            };
        } else if e.type_ == position {
            let (x, y) = ((data[2] >> 16) as i16, data[2] as i16);
            let Some(at) = self
                .conn
                .translate_coordinates(self.root, self.window, x, y)
                .ok()
                .and_then(|c| c.reply().ok())
            else {
                return;
            };
            self.editing.outside.source = data[0];
            self.editing.outside.at = (at.dst_x.into(), at.dst_y.into());
            if !std::mem::replace(&mut self.editing.outside.asked, true) {
                let _ = self
                    .conn
                    .convert_selection(self.window, selection, list, into, data[3]);
            }
            let yes = u32::from(!self.modal && self.takes(self.editing.outside.at));
            // Bit 1: positions are wanted everywhere in the window.
            self.answer(status, [self.window, yes | 2, 0, 0, yes * copy]);
        } else if e.type_ == leave {
            self.editing.outside = Outside::default();
        } else if e.type_ == drop {
            if self.editing.outside.carried.is_some() {
                self.dropped();
            } else {
                self.editing.outside.released = true;
            }
        }
    }

    /// What the drag carries has arrived.
    pub(super) fn drop_data(&mut self, e: &SelectionNotifyEvent) {
        if e.selection != self.atoms.XdndSelection {
            return;
        }
        let bytes = (e.property != NONE)
            .then(|| {
                // 1 MiB of names is more than a wheel holds.
                let any = AtomEnum::ANY;
                self.conn
                    .get_property(true, self.window, e.property, any, 0, 1 << 18)
                    .ok()?
                    .reply()
                    .ok()
            })
            .flatten()
            .map(|reply| reply.value)
            .unwrap_or_default();
        self.editing.outside.carried = Some(dropped_names(&String::from_utf8_lossy(&bytes)));
        if self.editing.outside.released {
            self.dropped();
        }
    }

    fn dropped(&mut self) {
        let outside = &self.editing.outside;
        let (at, names) = (outside.at, outside.carried.clone().unwrap_or_default());
        let taken = !self.modal && !names.is_empty() && self.takes(at);
        let (finished, copy) = (self.atoms.XdndFinished, self.atoms.XdndActionCopy);
        let taken_word = u32::from(taken);
        self.answer(finished, [self.window, taken_word, taken_word * copy, 0, 0]);
        self.editing.outside = Outside::default();
        if !taken {
            return;
        }
        if let Some(to) = self.under(at, None).and_then(Target::dest) {
            let effects = self.session.drop_items(&names, to);
            self.perform(effects);
        } else {
            self.session.drop_on_icon(&names);
            self.stale = true;
        }
    }

    /// For the run that drives the window: the places of the wheel. `row0` is the hub, `row1` on
    /// the slots, `gapN` between slot N-1 and N, `kidN` the open ring.
    #[cfg(feature = "e2e")]
    pub(super) fn report_wheel(&self, put: &mut dyn FnMut(&str, Rect)) {
        use whirl_core::editor::Spot;
        use whirl_core::geometry::{HUB, OUTER, R as RING, SIZE, child_arc, pt};
        let Some(model) = self.session.model().filter(|_| self.view.wheels) else {
            return;
        };
        let canvas = self.frame.canvas;
        let unit = f64::from(canvas.w) / SIZE;
        let point = |r: f64, deg: f64| {
            let (x, y) = pt(r, deg);
            Rect {
                x: canvas.x + (x * unit) as i32,
                y: canvas.y + (y * unit) as i32,
                w: 0,
                h: 0,
            }
        };
        let count = |list| editor::len_of(model.config(), &model.wheel, list);
        let slots = count(Spot::Slot(0));
        put("row0", point(0.0, 0.0));
        for i in 0..slots {
            let step = 360.0 / slots as f64;
            put(
                &format!("row{}", i + 1),
                point((HUB + RING) / 2.0, i as f64 * step),
            );
            let between = (i as f64 - 0.5) * step;
            put(&format!("gap{i}"), point((HUB + RING) / 2.0, between));
        }
        if let Some(slot) = model.ring {
            let children = count(Spot::Child(slot, 0));
            let mut arc = child_arc(slot, slots, children);
            let held = match model.sub {
                None => children,
                Some(child) => {
                    arc.start += child as f64 * arc.width;
                    1 + count(Spot::Sub(slot, child, 0))
                }
            };
            for i in 0..held {
                let angle = arc.start + i as f64 * arc.width;
                put(&format!("kid{i}"), point((RING + OUTER) / 2.0, angle));
            }
        }
    }
}
