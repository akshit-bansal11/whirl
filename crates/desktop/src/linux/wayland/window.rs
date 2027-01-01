//! The wheel's window: one see-through layer surface over the whole output, above the others,
//! and the wheel on a subsurface of its own, so that a big screen costs no big buffers. Nothing
//! is kept while the wheel is hidden.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsFd as _;
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use wayland_client::protocol::{wl_buffer, wl_shm, wl_subsurface, wl_surface};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1;
use wayland_protocols::wp::viewporter::client::wp_viewport;
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use whirl_core::layout::{Bounds, region_radius};

use super::{Globals, OnTop};

/// A picture in memory that the compositor reads.
pub struct Buffer {
    buffer: wl_buffer::WlBuffer,
    file: File,
    side: (u32, u32),
    /// The compositor may still be reading it.
    busy: Arc<AtomicBool>,
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

/// A file of this process only, gone from the folder at once. New, it holds clear pixels.
pub(super) fn memory(bytes: u64) -> io::Result<File> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::path::Path::new(&dir).join(format!("whirl-shm-{}-{n}", std::process::id()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    fs::remove_file(&path)?;
    file.set_len(bytes)?;
    Ok(file)
}

impl Buffer {
    pub fn new(globals: &Globals, width: u32, height: u32) -> Option<Self> {
        let bytes = i32::try_from(u64::from(width) * u64::from(height) * 4).ok()?;
        let file = memory(u64::try_from(bytes).ok()?).ok()?;
        let busy = Arc::new(AtomicBool::new(false));
        let pool = globals
            .shm
            .create_pool(file.as_fd(), bytes, &globals.queue, ());
        let (w, h) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        let format = wl_shm::Format::Argb8888;
        let buffer = pool.create_buffer(0, w, h, w * 4, format, &globals.queue, busy.clone());
        pool.destroy();
        Some(Self {
            buffer,
            file,
            side: (width, height),
            busy,
        })
    }
}

/// What the parent surface is: a layer over everything, or, on GNOME, which has no layers, a
/// maximised see-through window.
pub enum Role {
    Layer(zwlr_layer_surface_v1::ZwlrLayerSurfaceV1),
    Window(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel),
}

/// The surfaces of the wheel on screen.
pub struct Overlay {
    pub parent: wl_surface::WlSurface,
    pub role: Role,
    /// The size the window was last told, until the surface is configured with it.
    pub told: Option<(u32, u32)>,
    child: wl_surface::WlSurface,
    sub: wl_subsurface::WlSubsurface,
    parent_view: Option<wp_viewport::WpViewport>,
    child_view: Option<wp_viewport::WpViewport>,
    fraction: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    /// The output's size, once the compositor has said it.
    pub size: Option<(u32, u32)>,
    /// Pixels to a unit, once known.
    pub scale: Option<f64>,
    pub bounds: Option<Bounds>,
    /// The wheel asked for the keyboard.
    pub keyboard: bool,
    pub ringed: bool,
    /// The clear picture of the whole output, where there is no viewporter.
    full: Option<Buffer>,
    /// The wheel's two pictures, taken in turn.
    buffers: [Option<Buffer>; 2],
    /// A picture could not be shown because both were in use.
    pub stale: bool,
}

impl Overlay {
    /// Asks for the surfaces. They are on screen once the compositor has configured them.
    pub fn new(globals: &Globals) -> Self {
        let queue = &globals.queue;
        let parent = globals.compositor.create_surface(queue, ());
        let role = match &globals.on_top {
            OnTop::Layer(shell) => {
                let layer = shell.get_layer_surface(
                    &parent,
                    None,
                    zwlr_layer_shell_v1::Layer::Overlay,
                    "whirl".to_owned(),
                    queue,
                    (),
                );
                use zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
                layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
                // sway says where a resting pointer is only to a surface that asks for the
                // keyboard. A wheel that is not to have it gives it up once it has its content.
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                Role::Layer(layer)
            }
            OnTop::Window(base) => {
                let surface = base.get_xdg_surface(&parent, queue, ());
                let window = surface.get_toplevel(queue, ());
                window.set_title("Whirl".to_owned());
                window.set_app_id("io.github.akshit-bansal11.whirl".to_owned());
                window.set_maximized();
                Role::Window(surface, window)
            }
        };
        let child = globals.compositor.create_surface(queue, ());
        let sub = globals
            .subcompositor
            .get_subsurface(&child, &parent, queue, ());
        sub.set_desync();
        // All of the pointer is the parent's, in the output's coordinates.
        let nothing = globals.compositor.create_region(queue, ());
        child.set_input_region(Some(&nothing));
        nothing.destroy();
        let view = |surface: &wl_surface::WlSurface| {
            let porter = globals.viewporter.as_ref()?;
            Some(porter.get_viewport(surface, queue, ()))
        };
        let (parent_view, child_view) = (view(&parent), view(&child));
        let fraction = globals
            .fractional
            .as_ref()
            .filter(|_| child_view.is_some())
            .map(|manager| manager.get_fractional_scale(&parent, queue, ()));
        parent.commit();
        Self {
            parent,
            role,
            told: None,
            child,
            sub,
            parent_view,
            child_view,
            fraction,
            size: None,
            scale: None,
            bounds: None,
            keyboard: false,
            ringed: false,
            full: None,
            buffers: [None, None],
            stale: false,
        }
    }

    pub fn has_fraction(&self) -> bool {
        self.fraction.is_some()
    }

    /// The compositor gave the size: the clear picture goes on, and with it the surface is there.
    pub fn configure(&mut self, globals: &Globals, serial: u32, width: u32, height: u32) {
        match &self.role {
            Role::Layer(layer) => layer.ack_configure(serial),
            Role::Window(surface, _) => surface.ack_configure(serial),
        }
        self.size = Some((width, height));
        match (&self.parent_view, &globals.clear) {
            (Some(view), Some(clear)) => {
                view.set_destination(width.max(1) as i32, height.max(1) as i32);
                self.parent.attach(Some(&clear.buffer), 0, 0);
            }
            _ => {
                self.full = Buffer::new(globals, width.max(1), height.max(1));
                if let Some(full) = &self.full {
                    self.parent.attach(Some(&full.buffer), 0, 0);
                }
            }
        }
        self.parent.commit();
    }

    /// What takes the mouse: all of the output while the wheel has the keyboard, so that a press
    /// beside it is known, else the wheel's circle, so that a notice is in nobody's way.
    fn input(&self, globals: &Globals) {
        let Some(bounds) = self.bounds.filter(|_| !self.keyboard) else {
            self.parent.set_input_region(None);
            return;
        };
        let region = globals.compositor.create_region(&globals.queue, ());
        let r = region_radius(bounds.size, self.ringed);
        let middle = bounds.size as i32 / 2;
        for y in -r..r {
            let half = f64::from((r * r - y * y).max(0)).sqrt() as i32;
            region.add(bounds.x + middle - half, bounds.y + middle + y, half * 2, 1);
        }
        self.parent.set_input_region(Some(&region));
        region.destroy();
    }

    pub fn show(&mut self, globals: &Globals, bounds: Bounds) {
        self.bounds = Some(bounds);
        self.ringed = false;
        self.sub.set_position(bounds.x, bounds.y);
        self.input(globals);
        self.parent.commit();
    }

    pub fn shape(&mut self, globals: &Globals, ringed: bool) {
        self.ringed = ringed;
        self.input(globals);
        self.parent.commit();
    }

    /// A window of its own gets the keyboard when the compositor gives it; a layer asks.
    pub fn take_keyboard(&mut self, globals: &Globals) {
        self.keyboard = true;
        self.interactive(true);
        self.input(globals);
        self.parent.commit();
    }

    fn interactive(&self, keyboard: bool) {
        use zwlr_layer_surface_v1::KeyboardInteractivity;
        if let Role::Layer(layer) = &self.role {
            layer.set_keyboard_interactivity(if keyboard {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            });
        }
    }

    pub fn settle(&mut self) {
        if !self.keyboard {
            self.interactive(false);
            self.parent.commit();
        }
    }

    pub fn present(&mut self, globals: &Globals, pixels: &[u8], size: u32, top: u32, height: u32) {
        let Some(bounds) = self.bounds else {
            return;
        };
        let free = |b: &Option<Buffer>| b.as_ref().is_none_or(|b| !b.busy.load(Ordering::Acquire));
        let Some(slot) = self.buffers.iter_mut().find(|b| free(b)) else {
            self.stale = true;
            return;
        };
        if slot.as_ref().is_none_or(|b| b.side != (size, size)) {
            *slot = Buffer::new(globals, size, size);
        }
        let Some(buffer) = slot else {
            return;
        };
        // The whole picture: this buffer may be two pictures behind.
        if buffer.file.write_all_at(pixels, 0).is_err() {
            return;
        }
        buffer.busy.store(true, Ordering::Release);
        self.stale = false;
        let logical = bounds.size as i32;
        match &self.child_view {
            Some(view) => view.set_destination(logical, logical),
            None => self
                .child
                .set_buffer_scale((size / bounds.size.max(1)).max(1) as i32),
        }
        self.child.attach(Some(&buffer.buffer), 0, 0);
        self.child
            .damage_buffer(0, top as i32, size as i32, height as i32);
        self.child.commit();
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        for view in [&self.parent_view, &self.child_view].into_iter().flatten() {
            view.destroy();
        }
        if let Some(fraction) = &self.fraction {
            fraction.destroy();
        }
        self.sub.destroy();
        self.child.destroy();
        match &self.role {
            Role::Layer(layer) => layer.destroy(),
            Role::Window(surface, window) => {
                window.destroy();
                surface.destroy();
            }
        }
        self.parent.destroy();
    }
}
