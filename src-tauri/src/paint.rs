//! Draws the wheel with Direct2D's software renderer on a memory bitmap. No Direct3D device is
//! made: that alone would cost tens of megabytes. Sizes and colours are those of the wheel units,
//! a 520 x 520 square.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

#[cfg(any(test, feature = "e2e"))]
pub use whirl_app::look::places;
use whirl_app::look::{
    self, Drawn, Matrix, NOTE_BASELINE, NOTE_FONT, NOTE_LINE, NOTE_SIDE, PICTURE_GROW,
    PICTURE_SIDE, Place, Rgba, STILL, about_centre, chain, lit, place_sized, plain, ring_sectors,
    sectors, slot_angle, slot_sectors,
};
use whirl_core::config::{IconWeight, Look, MAX_CHILDREN, SLOTS};
use whirl_core::geometry::{
    Arc, C, HUB, R, SIZE, hub_low_text, hub_name_sized, page_mark_half, page_marks, pt, sector,
    text_width,
};
#[cfg(test)]
use whirl_core::geometry::{OPTION_OUTER, OUTER};
use whirl_core::picture_icon;
#[cfg(test)]
use whirl_core::view::Mode;
use whirl_core::view::WheelModel;
use whirl_core::wheel_state::{Event, State, hub_middle, hub_text, marks, note_of, shown, step};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry, ID2D1SolidColorBrush,
    ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_LINE_METRICS,
    DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, DWriteCreateFactory, IDWriteFactory,
    IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, GetSysColor, HBITMAP, HDC, HGDIOBJ, SYS_COLOR_INDEX, SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

pub use whirl_app::frame::Frame;

use crate::motion::{Lit, Pose};
use crate::svg::Segment;

/// Direct2D's point and matrix types come from a crate that `windows` does not re-export, so
/// they are filled in through a struct that holds one.
macro_rules! point {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.x = $x as f32;
        p.y = $y as f32;
        p
    }};
}

/// The same, from a pair.
macro_rules! point_of {
    ($p:expr) => {{
        let (x, y) = $p;
        point!(x, y)
    }};
}

/// The slate colours of `tokens.css`, or the system's in a contrast theme.
#[derive(Clone, Copy)]
pub struct Colours {
    disc: D2D1_COLOR_F,
    hub: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
    sub: D2D1_COLOR_F,
    groove: D2D1_COLOR_F,
    rim: D2D1_COLOR_F,
    /// What cannot be used. Still 3:1 against the disc.
    dim: D2D1_COLOR_F,
    /// A contrast theme: (highlight, highlight text).
    contrast: Option<(D2D1_COLOR_F, D2D1_COLOR_F)>,
}

fn d2d(colour: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: colour.r,
        g: colour.g,
        b: colour.b,
        a: colour.a,
    }
}

pub fn rgb(value: u32) -> D2D1_COLOR_F {
    d2d(look::rgb(value))
}

fn shared(colours: &Colours) -> look::Colours {
    let one = |c: D2D1_COLOR_F| Rgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    };
    look::Colours {
        disc: one(colours.disc),
        hub: one(colours.hub),
        text: one(colours.text),
        sub: one(colours.sub),
        groove: one(colours.groove),
        rim: one(colours.rim),
        dim: one(colours.dim),
        contrast: colours.contrast.map(|(a, b)| (one(a), one(b))),
    }
}

impl From<look::Colours> for Colours {
    fn from(c: look::Colours) -> Self {
        Self {
            disc: d2d(c.disc),
            hub: d2d(c.hub),
            text: d2d(c.text),
            sub: d2d(c.sub),
            groove: d2d(c.groove),
            rim: d2d(c.rim),
            dim: d2d(c.dim),
            contrast: c.contrast.map(|(a, b)| (d2d(a), d2d(b))),
        }
    }
}

/// GDI keeps red low, a picture keeps it high.
pub(crate) const fn swap_red_blue(colour: u32) -> u32 {
    ((colour & 0xff) << 16) | (colour & 0xff00) | ((colour >> 16) & 0xff)
}

impl Colours {
    pub fn slate() -> Self {
        look::Colours::slate().into()
    }

    pub fn system() -> Self {
        let colour = |index: SYS_COLOR_INDEX| {
            // SAFETY: only reads a system setting.
            let bgr = unsafe { GetSysColor(index) };
            look::rgb(swap_red_blue(bgr))
        };
        look::Colours::contrasting(
            colour(COLOR_WINDOW),
            colour(COLOR_WINDOWTEXT),
            colour(COLOR_GRAYTEXT),
            colour(COLOR_HIGHLIGHT),
            colour(COLOR_HIGHLIGHTTEXT),
        )
        .into()
    }
}

/// A memory bitmap with premultiplied alpha, and the render target that draws on it.
/// The pictures of one surface by id and size in pixels, `None` for one that cannot be read.
type Pictures = Rc<RefCell<Vec<(String, u32, Option<ID2D1Bitmap>)>>>;

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    #[cfg(test)]
    bits: *const u8,
    /// Its side in pixels.
    pub size: u32,
    target: ID2D1DCRenderTarget,
    /// Loaded for what is shown on it, and freed with it.
    pictures: Pictures,
    own: stored::Cache,
}

impl Surface {
    /// The pixel at `(x, y)` as `[blue, green, red, alpha]`, premultiplied.
    #[cfg(test)]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let pixels = self.pixels();
        let at = ((y * self.size + x) * 4) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
    }

    #[cfg(test)]
    pub fn pixels(&self) -> &[u8] {
        // SAFETY: the bitmap is `size` x `size` x 4 bytes and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.bits, (self.size * self.size * 4) as usize) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: both were made by `Painter::surface` and are freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The note's text, in wheel units.
struct NoteBox {
    text: IDWriteTextLayout,
    top: f32,
}

/// The factories and the text formats. They are kept once made.
pub struct Painter {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    round: ID2D1StrokeStyle,
    wheel_font: PCWSTR,
    ui_font: PCWSTR,
    formats: HashMap<(bool, u32, bool), IDWriteTextFormat>,
    /// The look that is drawn, and its font family when it is one that is installed.
    pub look: Look,
    /// The weight of the icons as the look says it, else the one the config says.
    pub(super) weight: Option<IconWeight>,
    chosen: Option<HSTRING>,
    /// Where each sector's icon and label go: the search for it runs once per look.
    places: HashMap<(String, [u64; 3]), Rc<Place>>,
    /// Measured labels: a frame of a movement would otherwise measure them all again. Kept
    /// while the wheel is open.
    labels: HashMap<(String, u32, bool), (IDWriteTextLayout, f32, f32)>,
    /// Where the pictures of items are.
    pub pictures_dir: Option<PathBuf>,
    /// Made with the first picture and kept: a new one reads the list of codecs again.
    wic: std::cell::OnceCell<IWICImagingFactory>,
    /// Where the person's own icons are.
    pub(crate) own_dir: Option<std::path::PathBuf>,
}

/// The first family if it is installed, else the second.
fn family(write: &IDWriteFactory, wanted: PCWSTR, fallback: PCWSTR) -> PCWSTR {
    let mut fonts: Option<IDWriteFontCollection> = None;
    let (mut index, mut exists) = (0, BOOL::default());
    // SAFETY: plain COM calls with valid out pointers.
    unsafe {
        if write.GetSystemFontCollection(&mut fonts, false).is_ok()
            && let Some(fonts) = fonts
            && fonts
                .FindFamilyName(wanted, &mut index, &mut exists)
                .is_ok()
            && exists.as_bool()
        {
            return wanted;
        }
    }
    fallback
}

/// The names of the installed font families, in order.
pub fn fonts() -> Vec<String> {
    let mut names = Vec::new();
    // SAFETY: plain COM calls with valid out pointers; each name's buffer has room for its NUL.
    let mut read = || -> Result<()> {
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut all: Option<IDWriteFontCollection> = None;
            write.GetSystemFontCollection(&mut all, false)?;
            let Some(all) = all else {
                return Ok(());
            };
            for i in 0..all.GetFontFamilyCount() {
                let strings = all.GetFontFamily(i)?.GetFamilyNames()?;
                let (mut at, mut exists) = (0, BOOL::default());
                strings.FindLocaleName(w!("en-us"), &mut at, &mut exists)?;
                let at = if exists.as_bool() { at } else { 0 };
                let mut name = vec![0; strings.GetStringLength(at)? as usize + 1];
                strings.GetString(at, &mut name)?;
                name.pop();
                names.push(String::from_utf16_lossy(&name));
            }
            Ok(())
        }
    };
    if let Err(e) = read() {
        tracing::warn!("no list of fonts: {e}");
    }
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// A PNG of the one size as pixels of `side`, ready for Direct2D. `png` is read while the result
/// is used.
fn picture_source(factory: &IWICImagingFactory, png: &[u8], side: u32) -> Result<IWICBitmapSource> {
    // SAFETY: plain COM calls; `png` outlives the stream, as every caller keeps it.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        // Named, so that no codec has to be looked for.
        let decoder = factory.CreateDecoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if (w, h) != (PICTURE_SIDE, PICTURE_SIDE) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, side, side, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        converter.cast()
    }
}

fn imaging() -> Result<IWICImagingFactory> {
    // SAFETY: plain COM calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

/// Whether every pixel of a picture can be read.
pub fn is_picture(png: &[u8]) -> bool {
    let mut pixels = vec![0; (PICTURE_SIDE * PICTURE_SIDE * 4) as usize];
    let source = imaging().and_then(|factory| picture_source(&factory, png, PICTURE_SIDE));
    source.is_ok_and(|source| {
        // SAFETY: the buffer holds the whole picture.
        unsafe { source.CopyPixels(std::ptr::null(), PICTURE_SIDE * 4, &mut pixels) }.is_ok()
    })
}
#[path = "paint_icons.rs"]
mod stored;

struct Canvas<'a> {
    painter: &'a mut Painter,
    pictures: Pictures,
    /// Pixels of the surface in one wheel unit.
    scale: f32,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    /// Wheel units to pixels, with the opening growth.
    base: Matrix,
    /// The surface's own icons.
    own: &'a stored::Cache,
    /// A contrast theme: every icon takes the colour it is given.
    system: bool,
    /// How far each item is from its place: the slots, then the places of the open ring.
    shift: [(f32, f32); SHIFTS],
    /// Which of a sector is drawn: `ALL`, `BODY` or `CONTENT`.
    part: u8,
}

const ALL: u8 = 0;
const BODY: u8 = 1;
const CONTENT: u8 = 2;
/// A place for every slot and every item of the open ring, as `shift` counts them.
const SHIFTS: usize = SLOTS + MAX_CHILDREN;

impl Canvas<'_> {
    /// The picture `id` in a square of `side` pixels.
    fn bitmap(&self, id: &str, side: u32) -> Option<ID2D1Bitmap> {
        let held = self.pictures.borrow();
        if let Some(held) = held.iter().find(|(i, s, _)| i == id && *s == side) {
            return held.2.clone();
        }
        drop(held);
        let load = || {
            let file = self
                .painter
                .pictures_dir
                .as_ref()?
                .join(format!("{id}.png"));
            let png = std::fs::read(file).ok()?;
            let wic = &self.painter.wic;
            if wic.get().is_none() {
                let _ = wic.set(imaging().ok()?);
            }
            let source = picture_source(wic.get()?, &png, side).ok()?;
            // SAFETY: the source and `png` are alive; the bitmap takes a copy.
            unsafe { self.target.CreateBitmapFromWicBitmap(&source, None) }.ok()
        };
        let bitmap = load();
        if bitmap.is_none() {
            tracing::warn!("icon picture missing");
        }
        self.pictures
            .borrow_mut()
            .push((id.to_owned(), side, bitmap.clone()));
        bitmap
    }

    /// Draws the picture `id` as it is, centred on `(x, y)`. False when it cannot be read.
    fn picture(
        &self,
        id: &str,
        (x, y): (f32, f32),
        side: f32,
        opacity: f32,
        local: Matrix,
    ) -> bool {
        let k = self.scale;
        let pixels = (side * PICTURE_GROW * k).round().max(1.0);
        let Some(bitmap) = self.bitmap(id, pixels as u32) else {
            return false;
        };
        // On whole pixels, so that it stays sharp.
        let snap = |v: f32| (v * k - pixels / 2.0).round() / k;
        let (left, top) = (snap(x), snap(y));
        let rect = D2D_RECT_F {
            left,
            top,
            right: left + pixels / k,
            bottom: top + pixels / k,
        };
        self.transform(local);
        // SAFETY: drawing on our own target.
        unsafe {
            self.target.DrawBitmap(
                &bitmap,
                Some(&rect),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        };
        true
    }

    fn transform(&self, local: Matrix) {
        let [m11, m12, m21, m22, dx, dy] = chain(local, self.base);
        let mut m = D2D1_LAYER_PARAMETERS::default().maskTransform;
        (m.m11, m.m12, m.m21, m.m22, m.m31, m.m32) = (m11, m12, m21, m22, dx, dy);
        // SAFETY: the matrix outlives the call.
        unsafe { self.target.SetTransform(&m) };
    }

    fn colour(&self, colour: D2D1_COLOR_F, opacity: f32) -> &ID2D1SolidColorBrush {
        let colour = D2D1_COLOR_F {
            a: colour.a * opacity,
            ..colour
        };
        // SAFETY: the colour outlives the call.
        unsafe { self.brush.SetColor(&colour) };
        &self.brush
    }

    fn disc(&self, r: f64, colour: D2D1_COLOR_F) {
        let ellipse = circle(C as f32, C as f32, r as f32);
        // SAFETY: drawing on our own target.
        unsafe { self.target.FillEllipse(&ellipse, self.colour(colour, 1.0)) };
    }

    fn ring(&self, r: f64, width: f32, colour: D2D1_COLOR_F, opacity: f32) {
        let ellipse = circle(C as f32, C as f32, r as f32);
        // SAFETY: drawing on our own target.
        unsafe {
            self.target
                .DrawEllipse(&ellipse, self.colour(colour, opacity), width, None);
        }
    }

    /// The hold and progress ring, filled clockwise from the top.
    fn arc(&self, fraction: f32, colour: D2D1_COLOR_F) -> Result<()> {
        let r = look::ARC;
        if fraction >= 0.999 {
            self.ring(r, 5.0, colour, 1.0);
        } else if fraction > 0.0 {
            let to = f64::from(fraction) * 360.0;
            let path = self.path(|sink| {
                // SAFETY: a figure is begun before segments are added to it, and ended.
                unsafe {
                    sink.BeginFigure(point_of!(pt(r, 0.0)), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddArc(&arc(pt(r, to), r as f32, true, to > 180.0));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
            })?;
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .DrawGeometry(&path, self.colour(colour, 1.0), 5.0, None);
            }
        }
        Ok(())
    }

    fn path(
        &self,
        build: impl FnOnce(&windows::Win32::Graphics::Direct2D::ID2D1GeometrySink),
    ) -> Result<ID2D1PathGeometry> {
        // SAFETY: a new geometry is opened once, built and closed.
        unsafe {
            let path = self.painter.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            build(&sink);
            sink.Close()?;
            Ok(path)
        }
    }

    /// `text` with its baseline at `y`, centred on `x`, as SVG's `text-anchor: middle`.
    /// The layout of a line of the wheel font, its width and its baseline. Kept once made.
    fn label(
        &mut self,
        text: &str,
        font: f32,
        medium: bool,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let key = (text.to_owned(), font.to_bits(), medium);
        if let Some(label) = self.painter.labels.get(&key) {
            return Ok(label.clone());
        }
        let layout = self
            .painter
            .layout(&plain(text), false, font, medium, 1000.0)?;
        let (width, baseline) = measure(&layout)?;
        let label = (layout, width, baseline);
        self.painter.labels.insert(key, label.clone());
        Ok(label)
    }

    fn text(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        font: f32,
        medium: bool,
        colour: D2D1_COLOR_F,
        opacity: f32,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let (layout, width, baseline) = self.label(text, font, medium)?;
        // SAFETY: drawing on our own target.
        unsafe {
            self.target.DrawTextLayout(
                point!(x - width / 2.0, y - baseline),
                &layout,
                self.colour(colour, opacity),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// The icon `name`, `side` wide, centred on `(x, y)`.
    fn icon(
        &mut self,
        name: &str,
        (x, y): (f32, f32),
        side: f32,
        colour: D2D1_COLOR_F,
        opacity: f32,
        local: Matrix,
    ) -> Result<()> {
        // A picture comes with the icon that stands in for it: "auto:0123456789abcdef|Globe".
        let (name, stand_in) = name.split_once('|').unwrap_or((name, "lib:app-window"));
        let name = match picture_icon::id(name) {
            Some(id) if self.picture(id, (x, y), side, opacity, local) => return Ok(()),
            Some(_) => stand_in,
            None => name,
        };
        let k = side / 24.0;
        self.transform(chain(
            [k, 0.0, 0.0, k, x - side / 2.0, y - side / 2.0],
            local,
        ));
        let pixels = side * self.scale;
        // A missing name, or a damaged own icon, is drawn as the circle.
        if !self.stored(name, pixels, colour, opacity)? {
            self.stored("lib:circle", pixels, colour, opacity)?;
        }
        self.transform(local);
        Ok(())
    }

    fn sector(
        &mut self,
        drawn: &Drawn<'_>,
        colours: &Colours,
        opacity: f32,
        lit: f32,
        (local, upright): (Matrix, Matrix),
    ) -> Result<()> {
        self.transform(local);
        let shape = sector(drawn.r.0, drawn.r.1, drawn.a.0, drawn.a.1, drawn.gap);
        let body = self.path(|sink| {
            // SAFETY: a figure is begun before segments are added to it, and ended.
            unsafe {
                sink.BeginFigure(point_of!(shape.outer.start), D2D1_FIGURE_BEGIN_FILLED);
                add_arc(sink, &shape.outer, true);
                sink.AddLine(point_of!(shape.inner.start));
                add_arc(sink, &shape.inner, false);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        })?;
        let look_colours = shared(colours);
        let Some(item) = drawn.item else {
            if self.part == CONTENT {
                return Ok(());
            }
            let edge = d2d(look::empty_edge(&look_colours));
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .FillGeometry(&body, self.colour(colours.disc, opacity), None);
                self.target
                    .DrawGeometry(&body, self.colour(edge, opacity), 1.0, None);
            }
            return Ok(());
        };
        let style = look::style(drawn, item, &look_colours, lit);
        let (fill, edge, ink) = (d2d(style.fill), d2d(style.edge), d2d(style.ink));
        let name = d2d(style.name);
        let off = item.off.is_some();
        let rim = self.path(|sink| {
            // SAFETY: as above.
            unsafe {
                sink.BeginFigure(point_of!(shape.rim.start), D2D1_FIGURE_BEGIN_FILLED);
                add_arc(sink, &shape.rim, true);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        })?;
        let width = style.width;
        // SAFETY: drawing on our own target.
        if self.part != CONTENT {
            unsafe {
                self.target
                    .FillGeometry(&body, self.colour(fill, opacity), None);
            }
        }
        if self.part != CONTENT {
            unsafe {
                // A contrast theme outlines the whole sector as well.
                if let Some(outline) = style.outline {
                    self.target
                        .DrawGeometry(&body, self.colour(d2d(outline), opacity), 1.0, None);
                }
                self.target
                    .DrawGeometry(&rim, self.colour(edge, opacity), width, None);
            }
        }
        if self.part == BODY {
            return Ok(());
        }
        // An empty place of the settings' picture: a plus, and no words.
        if item.icon == "+" {
            let (x, y) = pt((drawn.r.0 + drawn.r.1) / 2.0, (drawn.a.0 + drawn.a.1) / 2.0);
            return self.text("+", (x as f32, y as f32), 22.0, false, ink, opacity);
        }
        // A picture keeps its own colours, so it is faded instead.
        let faded = if off { opacity * 0.5 } else { opacity };
        let turned = [drawn.a.0, drawn.a.1, drawn.r.1].map(f64::to_bits);
        let key = (item.label.clone(), turned);
        let place = match self.painter.places.get(&key) {
            Some(place) => place.clone(),
            None => {
                let sizes = self.painter.look.sizes();
                let place = Rc::new(place_sized(drawn, item, sizes, &mut |text, font| {
                    // A text that cannot be laid out is taken to be as wide as the wheel font
                    // makes it.
                    self.label(text, font as f32, false)
                        .map_or_else(|_| text_width(text, font), |(_, width, _)| width.into())
                }));
                self.painter.places.insert(key, place.clone());
                place
            }
        };
        self.transform(upright);
        self.icon(
            &item.icon,
            (place.x, place.icon_y),
            place.icon,
            ink,
            if item.icon.contains(':') {
                faded
            } else {
                opacity
            },
            upright,
        )?;
        self.text(
            &place.label,
            (place.text_x, place.text_y),
            place.font,
            false,
            name,
            opacity,
        )?;
        self.text(
            &place.more,
            (place.text_x, place.text_y + place.line),
            place.font,
            false,
            name,
            opacity,
        )
    }
}

/// The pages and rings, from the oldest to the newest.
fn menu(canvas: &mut Canvas<'_>, state: &State, pose: &Pose, colours: &Colours) -> Result<()> {
    let still = STILL;
    for old in pose.old.iter().flatten() {
        let Some(set) = state.model.as_ref().and_then(|m| m.sets.get(old.set)) else {
            continue;
        };
        let items: Vec<_> = set.slots.iter().map(Option::as_ref).collect();
        let local = about_centre(1.0, old.angle);
        for drawn in slot_sectors(&items, old.ring, None) {
            let lit = if drawn.selected { 1.0 } else { 0.0 };
            canvas.sector(&drawn, colours, old.opacity, lit, (local, local))?;
        }
        if let Some(ring) = old.ring {
            for drawn in ring_sectors(&items, ring, None, None) {
                canvas.sector(&drawn, colours, old.opacity, 0.0, (local, local))?;
            }
        }
    }
    let (angle, opacity) = pose.page;
    let local = about_centre(1.0, angle);
    let (slots, kids) = sectors(state);
    // While items slide, every body is drawn before any content, so that none hides another's.
    let sliding = canvas.shift.iter().any(|&s| s != (0.0, 0.0));
    let parts: &[u8] = if sliding { &[BODY, CONTENT] } else { &[ALL] };
    for &part in parts {
        canvas.part = part;
        for (i, drawn) in slots.iter().enumerate() {
            // The slot of an open ring stays lit whatever the highlight does.
            let lit = if state.ring == Some(i) {
                1.0
            } else {
                lit(drawn, Lit::Slot(i), pose)
            };
            let (dx, dy) = canvas.shift.get(i).copied().unwrap_or_default();
            let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], local);
            canvas.sector(drawn, colours, opacity, lit, (local, upright))?;
        }
    }
    canvas.part = ALL;
    canvas.transform(local);
    if colours.contrast.is_none() {
        for i in 1..=8 {
            let r = HUB + ((R - HUB) * f64::from(i)) / 9.0;
            canvas.ring(r, 1.0, colours.groove, opacity);
        }
    }
    let items: Vec<_> = shown(state)
        .iter()
        .map(|s| s.as_ref().map(|s| s.item))
        .collect();
    if let Some((slot, out)) = pose.closing {
        let going = ring_sectors(&items, slot, None, None);
        fan(
            canvas,
            &going,
            slot_angle(slot, items.len()),
            (out, out),
            None,
            colours,
        )?;
    }
    if let Some(ring) = state.ring {
        // The options of a child come out of it, a ring out of its slot.
        let from = match (state.sub, kids.first()) {
            (Some(_), Some(anchor)) => (anchor.a.0 + anchor.a.1) / 2.0,
            _ => slot_angle(ring, items.len()),
        };
        let seen = opacity * (0.35 + 0.65 * pose.ring);
        for &part in parts {
            canvas.part = part;
            fan(canvas, &kids, from, (pose.ring, seen), Some(pose), colours)?;
        }
        canvas.part = ALL;
    }
    canvas.transform(still);
    Ok(())
}

/// A ring that is `out` of the way out of its slot: it turns about the middle of the wheel from
/// the slot's angle and grows to its full radius. Icons and labels stay upright.
fn fan(
    canvas: &mut Canvas<'_>,
    kids: &[Drawn<'_>],
    from: f64,
    (out, opacity): (f32, f32),
    pose: Option<&Pose>,
    colours: &Colours,
) -> Result<()> {
    for (i, drawn) in kids.iter().enumerate() {
        let (local, upright) = look::fan_turn(drawn, from, out);
        // A ring on its way back has nothing that slides.
        let (dx, dy) = pose
            .and_then(|_| canvas.shift.get(SLOTS + i).copied())
            .unwrap_or_default();
        let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], upright);
        // The child whose options are showing stays lit, as the slot of a ring does.
        let lit = pose.map_or(0.0, |pose| {
            if drawn.anchor {
                1.0
            } else {
                lit(drawn, Lit::Child(i), pose)
            }
        });
        canvas.sector(drawn, colours, opacity, lit, (local, upright))?;
    }
    Ok(())
}

/// A rectangle whose two ends are half circles. As wide as high, it is a circle.
fn pill(x: f32, y: f32, half_width: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x - half_width,
            top: y - r,
            right: x + half_width,
            bottom: y + r,
        },
        radiusX: r,
        radiusY: r,
    }
}

fn circle(x: f32, y: f32, r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: point!(x, y),
        radiusX: r,
        radiusY: r,
    }
}

/// An arc of a sector. One over half a turn goes in two halves: Direct2D finds the middle from the
/// two ends, which all but meet when one item fills the ring, and can put it in the wrong place.
fn add_arc(sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink, a: &Arc, clockwise: bool) {
    let r = a.r as f32;
    let half = a.large.then(|| pt(a.r, (a.from + a.to) / 2.0));
    for end in half.into_iter().chain([a.end]) {
        // SAFETY: the caller has begun a figure on this sink.
        unsafe { sink.AddArc(&arc(end, r, clockwise, false)) };
    }
}

fn arc((x, y): (f64, f64), r: f32, clockwise: bool, large: bool) -> D2D1_ARC_SEGMENT {
    D2D1_ARC_SEGMENT {
        point: point!(x, y),
        size: D2D_SIZE_F {
            width: r,
            height: r,
        },
        rotationAngle: 0.0,
        sweepDirection: if clockwise {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        },
        arcSize: if large {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    }
}

fn trace(sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink, segments: &[Segment]) {
    let mut open = false;
    for segment in segments {
        // SAFETY: a figure is begun before segments are added to it, and ended. Path data always
        // starts with a move.
        unsafe {
            match *segment {
                Segment::Move(x, y) => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(point!(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Segment::Line(x, y) if open => sink.AddLine(point!(x, y)),
                Segment::Cubic(c) if open => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: point!(c[0], c[1]),
                    point2: point!(c[2], c[3]),
                    point3: point!(c[4], c[5]),
                }),
                Segment::Arc {
                    r,
                    rotation,
                    large,
                    sweep,
                    to,
                } if open => {
                    let mut segment = arc((to.0.into(), to.1.into()), r.0, sweep, large);
                    segment.size.height = r.1;
                    segment.rotationAngle = rotation;
                    sink.AddArc(&segment);
                }
                Segment::Close if open => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                _ => {}
            }
        }
    }
    if open {
        // SAFETY: the figure is open.
        unsafe { sink.EndFigure(D2D1_FIGURE_END_OPEN) };
    }
}

/// The width of a one-line layout and the distance from its top to its baseline.
fn measure(layout: &IDWriteTextLayout) -> Result<(f32, f32)> {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    let mut lines = [DWRITE_LINE_METRICS::default()];
    let mut count = 0;
    // SAFETY: plain COM calls with valid out pointers. A second line would only make the second
    // call fail, and one is asked for.
    unsafe {
        layout.GetMetrics(&mut metrics)?;
        layout.GetLineMetrics(Some(&mut lines), &mut count)?;
    }
    Ok((metrics.widthIncludingTrailingWhitespace, lines[0].baseline))
}

impl Painter {
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory calls.
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 4.0,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self {
                wheel_font: family(&write, w!("Cascadia Mono"), w!("Consolas")),
                ui_font: family(&write, w!("Segoe UI Variable Text"), w!("Segoe UI")),
                formats: HashMap::new(),
                look: Look::default(),
                weight: None,
                chosen: None,
                places: HashMap::new(),
                labels: HashMap::new(),
                pictures_dir: crate::auto_icons::dir(),
                wic: Default::default(),
                own_dir: crate::own_icons::folder(),
                d2d,
                write,
                round,
            })
        }
    }

    /// Draws in `look` from now on. A font that is not installed draws as Whirl's own.
    pub fn set_look(&mut self, look: &Look) {
        if *look == self.look {
            return;
        }
        self.weight = Some(look.icon_weight);
        let name = HSTRING::from(look.font.as_str());
        let found = !look.font.is_empty()
            && !family(&self.write, PCWSTR(name.as_ptr()), PCWSTR::null()).is_null();
        self.chosen = found.then_some(name);
        self.look = look.clone();
        self.formats.clear();
        self.labels.clear();
        self.places.clear();
    }

    /// A new picture of one set of `model`, `size` pixels square. Also for a preview elsewhere:
    /// a painter belongs to the thread that made it, and shares nothing with another.
    pub fn preview(
        &mut self,
        model: WheelModel,
        set: usize,
        on: Option<usize>,
        size: u32,
        colours: &Colours,
    ) -> Result<Surface> {
        let mut state = step(State::default(), Event::Model(model)).0;
        state.set = set.min(
            state
                .model
                .as_ref()
                .map_or(0, |m| m.sets.len().saturating_sub(1)),
        );
        state.on = on;
        let surface = self.surface(size)?;
        self.draw(&surface, &state, Frame::default(), colours)?;
        Ok(surface)
    }

    /// One icon alone on a transparent square of `size` pixels, for a list elsewhere.
    pub fn glyph(&mut self, name: &str, size: u32, colour: D2D1_COLOR_F) -> Result<Surface> {
        let surface = self.surface(size)?;
        let target = surface.target.clone();
        // SAFETY: the brush belongs to this target and is dropped with the canvas.
        let brush = unsafe { target.CreateSolidColorBrush(&colour, None)? };
        let still = STILL;
        let mut canvas = Canvas {
            painter: self,
            pictures: surface.pictures.clone(),
            scale: 1.0,
            base: still,
            target,
            brush,
            own: &surface.own,
            system: crate::own_icons::high_contrast(),
            shift: [(0.0, 0.0); SHIFTS],
            part: ALL,
        };
        // SAFETY: every draw call is between BeginDraw and EndDraw.
        unsafe {
            canvas.target.BeginDraw();
            canvas.target.Clear(None);
        }
        let middle = size as f32 / 2.0;
        let drawn = canvas.icon(name, (middle, middle), size as f32, colour, 1.0, still);
        // SAFETY: as above.
        let ended = unsafe { canvas.target.EndDraw(None, None) };
        // SAFETY: waits until GDI has written what was drawn.
        let _ = unsafe { GdiFlush() };
        drawn.and(ended).map(|()| surface)
    }

    /// A transparent square of `size` pixels.
    pub fn surface(&self, size: u32) -> Result<Surface> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                // Negative: the first row is the top one.
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        // SAFETY: the DC and the bitmap are ours; `Surface` frees them. The target is made first,
        // so that a failure here leaks nothing.
        unsafe {
            let target = self.d2d.CreateDCRenderTarget(&properties)?;
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let surface = Surface {
                old: SelectObject(dc, bitmap.into()),
                dc,
                bitmap,
                #[cfg(test)]
                bits: bits.cast_const().cast(),
                size,
                target,
                pictures: Pictures::default(),
                own: Default::default(),
            };
            let all = RECT {
                left: 0,
                top: 0,
                right: size as i32,
                bottom: size as i32,
            };
            surface.target.BindDC(dc, &all)?;
            surface
                .target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(surface)
        }
    }

    /// Frees what only an open wheel needs.
    pub fn trim(&mut self) {
        self.labels = HashMap::new();
        self.places = HashMap::new();
    }

    fn format(&mut self, ui: bool, font: f32, medium: bool) -> Result<IDWriteTextFormat> {
        let key = (ui, font.to_bits(), medium);
        if let Some(format) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let weight = if medium {
            DWRITE_FONT_WEIGHT_MEDIUM
        } else {
            DWRITE_FONT_WEIGHT_REGULAR
        };
        let wheel_font = self
            .chosen
            .as_ref()
            .map_or(self.wheel_font, |name| PCWSTR(name.as_ptr()));
        // SAFETY: the names are null-terminated strings that outlive the call.
        let format = unsafe {
            self.write.CreateTextFormat(
                if ui { self.ui_font } else { wheel_font },
                None::<&IDWriteFontCollection>,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font,
                w!("en-us"),
            )?
        };
        self.formats.insert(key, format.clone());
        Ok(format)
    }

    fn layout(
        &mut self,
        text: &str,
        ui: bool,
        font: f32,
        medium: bool,
        width: f32,
    ) -> Result<IDWriteTextLayout> {
        let format = self.format(ui, font, medium)?;
        let text = HSTRING::from(text);
        // SAFETY: the text is copied into the layout.
        unsafe { self.write.CreateTextLayout(&text, &format, width, 1000.0) }
    }

    fn note_box(&mut self, text: &str) -> Result<NoteBox> {
        let layout = self.layout(&plain(text), true, NOTE_FONT, false, NOTE_SIDE)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: plain COM calls on our own layout.
        unsafe {
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, NOTE_LINE, NOTE_BASELINE)?;
            layout.GetMetrics(&mut metrics)?;
        }
        let top = C as f32 - metrics.height.min(NOTE_SIDE) / 2.0;
        Ok(NoteBox { text: layout, top })
    }

    /// Draws the wheel of `state` over the whole of `surface`.
    pub fn draw(
        &mut self,
        surface: &Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
    ) -> Result<()> {
        self.draw_shifted(surface, state, frame, colours, [(0.0, 0.0); SHIFTS])
    }

    /// `draw` with items away from their places, for the settings, where they slide.
    pub fn draw_shifted(
        &mut self,
        surface: &Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
        shift: [(f32, f32); SHIFTS],
    ) -> Result<()> {
        let target = surface.target.clone();
        // SAFETY: the brush belongs to this target and is dropped with the canvas.
        let brush = unsafe { target.CreateSolidColorBrush(&colours.disc, None)? };
        let k = surface.size as f32 / SIZE as f32;
        let grow = 0.96 + 0.04 * frame.enter;
        let mut canvas = Canvas {
            painter: self,
            pictures: surface.pictures.clone(),
            scale: k,
            base: chain(about_centre(grow, 0.0), [k, 0.0, 0.0, k, 0.0, 0.0]),
            target,
            brush,
            own: &surface.own,
            system: colours.contrast.is_some(),
            shift,
            part: ALL,
        };
        // SAFETY: every draw call is between BeginDraw and EndDraw.
        unsafe {
            canvas.target.BeginDraw();
            canvas.target.Clear(None);
        }
        let drawn = paint(&mut canvas, state, frame, colours);
        // SAFETY: as above.
        let ended = unsafe { canvas.target.EndDraw(None, None) };
        // SAFETY: waits until GDI has written what was drawn.
        let _ = unsafe { GdiFlush() };
        drawn.and(ended)
    }
}

fn paint(canvas: &mut Canvas<'_>, state: &State, frame: Frame, colours: &Colours) -> Result<()> {
    let Some(model) = state.model.as_ref() else {
        return Ok(());
    };
    let still = STILL;
    canvas.transform(still);
    // Barely there, but Windows gives the mouse to any pixel that is not fully clear: the gaps
    // between ring and slots belong to the wheel.
    let reach = look::reach(state.ring.is_some() || frame.pose.closing.is_some());
    canvas.disc(
        reach,
        D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0 / 255.0,
        },
    );
    canvas.disc(R, colours.disc);
    let note = note_of(state);
    if !model.waiting && note.is_none() {
        menu(canvas, state, &frame.pose, colours)?;
        canvas.transform(still);
    }
    match colours.contrast {
        Some((highlight, _)) if frame.focused => canvas.ring(R, 3.0, highlight, 1.0),
        _ => canvas.ring(R, 1.0, colours.rim, 1.0),
    }
    if let Some(note) = note {
        let boxed = canvas.painter.note_box(&note.text)?;
        let brush = canvas.colour(colours.text, 1.0);
        // SAFETY: drawing on our own target.
        unsafe {
            canvas.target.DrawTextLayout(
                point!(C as f32 - NOTE_SIDE / 2.0, boxed.top),
                &boxed.text,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        return Ok(());
    }
    canvas.disc(HUB, colours.hub);
    canvas.ring(HUB, 1.0, colours.rim, 1.0);
    if state.holding.is_some() {
        canvas.arc(frame.hold, colours.text)?;
    }
    if let Some(progress) = state.progress {
        canvas.arc(progress, colours.text)?;
    }
    let [top, _, low] = hub_text(state);
    let middle = hub_middle(state);
    let text_size = canvas.painter.look.sizes().text;
    let mut width = |text: &str, font: f64, medium: bool| {
        // A text that cannot be laid out is taken to be as wide as the wheel font makes it.
        canvas
            .label(text, font as f32, medium)
            .map_or_else(|_| text_width(text, font), |(_, width, _)| width.into())
    };
    let name = hub_name_sized(&middle, text_size, &mut |text, font| {
        width(text, font, true)
    });
    let low = hub_low_text(&low, name.low_y, &mut |text, font| width(text, font, false));
    let c = C as f32;
    canvas.text(&top, (c, c - 16.0), 13.0, false, colours.sub, 1.0)?;
    for (line, y) in [(&name.text, name.text_y), (&name.more, name.more_y)] {
        canvas.text(
            line,
            (c, y as f32),
            name.font as f32,
            true,
            colours.text,
            1.0,
        )?;
    }
    let low_y = name.low_y as f32;
    canvas.text(&low, (c, low_y), 13.0, false, colours.sub, 1.0)?;
    for (i, (x, y)) in page_marks(marks(state)).enumerate() {
        let (x, y) = (x as f32, y as f32);
        let colour = if i == state.set {
            colours.text
        } else {
            colours.dim
        };
        let (w, h) = page_mark_half(i == state.set);
        let (w, h) = (w as f32, h as f32);
        let brush = canvas.colour(colour, 1.0);
        // SAFETY: drawing on our own target.
        unsafe {
            canvas.target.FillRoundedRectangle(&pill(x, y, w, h), brush);
            if state.mark == Some(i) {
                let ring = pill(x, y, w + 3.5, h + 3.5);
                canvas.target.DrawRoundedRectangle(&ring, brush, 1.0, None);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "paint_compare.rs"]
mod compare;

#[cfg(test)]
mod tests;
