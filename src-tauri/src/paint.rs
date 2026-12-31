//! Draws the wheel with Direct2D's software renderer on a memory bitmap. No Direct3D device is
//! made: that alone would cost tens of megabytes. Sizes and colours are those of the wheel units,
//! a 520 x 520 square.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

use whirl_core::geometry::{
    self, C, HUB, HUE, ICON, OUTER, R, SIZE, THIN, THIN_FONT, THIN_ICON, encode, from_oklab,
    outer_label, pt, sector, shade, thin_line, to_oklab,
};
use whirl_core::picture_icon;
#[cfg(test)]
use whirl_core::view::Mode;
use whirl_core::view::{ViewItem, WheelModel};
use whirl_core::wheel_state::{
    Event, State, clip, fan_of, hub_text, label_width, note_of, outer_text, shown, step,
};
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

use crate::icons::{ICONS, Shape};
use crate::motion::{Lit, Pose};
use crate::svg::{self, Segment};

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

/// A picture is drawn this much larger than a built-in icon, whose strokes leave a margin.
const PICTURE_GROW: f32 = 1.15;
/// The side of a stored picture.
const PICTURE_SIDE: u32 = 96;
const NOTE_SIDE: f32 = 224.0;
const NOTE_GAP: f32 = 12.0;
const NOTE_FONT: f32 = 15.0;
const NOTE_LINE: f32 = NOTE_FONT * 1.45;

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

pub fn rgb(value: u32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((value >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

fn white(alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

impl Colours {
    pub fn slate() -> Self {
        Self {
            disc: rgb(0x1d1d1f),
            hub: rgb(0x060607),
            text: rgb(0xf4f4f5),
            sub: rgb(0xa5a5ab),
            groove: white(15.0 / 255.0),
            rim: white(36.0 / 255.0),
            dim: rgb(0x7a7a80),
            contrast: None,
        }
    }

    pub fn system() -> Self {
        let colour = |index: SYS_COLOR_INDEX| {
            // SAFETY: only reads a system setting.
            let bgr = unsafe { GetSysColor(index) };
            rgb(((bgr & 0xff) << 16) | (bgr & 0xff00) | ((bgr >> 16) & 0xff))
        };
        let (canvas, text) = (colour(COLOR_WINDOW), colour(COLOR_WINDOWTEXT));
        Self {
            disc: canvas,
            hub: canvas,
            text,
            sub: text,
            groove: D2D1_COLOR_F::default(),
            rim: text,
            dim: colour(COLOR_GRAYTEXT),
            contrast: Some((colour(COLOR_HIGHLIGHT), colour(COLOR_HIGHLIGHTTEXT))),
        }
    }
}

/// `color-mix(in oklab, hue 42%, disc)`, the fill of a selected sector.
fn selected_fill(hue: D2D1_COLOR_F, disc: D2D1_COLOR_F) -> D2D1_COLOR_F {
    // As 0xRRGGBB, the form the shared colour maths takes.
    let oklab = |c: D2D1_COLOR_F| {
        let byte = |v: f32| (v * 255.0).round() as u32;
        to_oklab(geometry::linear(
            (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b),
        ))
    };
    let (h, d) = (oklab(hue), oklab(disc));
    let [r, g, b] = from_oklab([0, 1, 2].map(|i| h[i] * 0.42 + d[i] * 0.58));
    D2D1_COLOR_F {
        r: encode(r) as f32,
        g: encode(g) as f32,
        b: encode(b) as f32,
        a: 1.0,
    }
}

/// An affine transform `[m11, m12, m21, m22, dx, dy]`, applied to row vectors.
type Matrix = [f32; 6];

/// `first`, then `then`.
fn chain(first: Matrix, then: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = first;
    let [g, h, i, j, k, l] = then;
    [
        a * g + b * i,
        a * h + b * j,
        c * g + d * i,
        c * h + d * j,
        e * g + f * i + k,
        e * h + f * j + l,
    ]
}

/// Scales by `k` and turns by `degrees`, both about the centre of the wheel.
fn about_centre(k: f32, degrees: f32) -> Matrix {
    let c = C as f32;
    about((c, c), k, degrees)
}

/// Scales by `k` and turns by `degrees`, both about `(x, y)`.
fn about((x, y): (f32, f32), k: f32, degrees: f32) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    chain(
        chain(
            [1.0, 0.0, 0.0, 1.0, -x, -y],
            [k * cos, k * sin, -k * sin, k * cos, 0.0, 0.0],
        ),
        [1.0, 0.0, 0.0, 1.0, x, y],
    )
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

/// What changes a picture besides the wheel's state. All are 0..1.
#[derive(Clone, Copy)]
pub struct Frame {
    /// How far the opening fade and growth are. 1 is done.
    pub enter: f32,
    /// The ring, the pages and the highlight in movement.
    pub pose: Pose,
    /// How far the hold ring has filled.
    pub hold: f32,
    /// The Undo button has the keyboard.
    pub undo_focused: bool,
    /// The wheel has the keyboard.
    pub focused: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            enter: 1.0,
            pose: Pose::default(),
            hold: 0.0,
            undo_focused: false,
            focused: false,
        }
    }
}

/// The note's text and its Undo button, in wheel units.
struct NoteBox {
    text: IDWriteTextLayout,
    top: f32,
    button: Option<D2D_RECT_F>,
}

/// One drawn sector.
struct Drawn<'a> {
    item: Option<&'a ViewItem>,
    /// Its colour, `0xRRGGBB`.
    hue: u32,
    selected: bool,
    r: (f64, f64),
    a: (f64, f64),
    gap: f64,
    /// The child whose options follow it.
    anchor: bool,
}

/// The factories and the text formats. They are kept once made.
pub struct Painter {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    round: ID2D1StrokeStyle,
    wheel_font: PCWSTR,
    ui_font: PCWSTR,
    formats: HashMap<(bool, u32, bool), IDWriteTextFormat>,
    /// Icon outlines by their path data, and measured labels: a frame of a movement would
    /// otherwise make them all again. Kept while the wheel is open.
    paths: HashMap<&'static str, ID2D1PathGeometry>,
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

/// `text` on one line and in its own order: line breaks, other control characters and
/// direction overrides, with which a window title could pose as another, become spaces.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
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
    shift: [(f32, f32); 16],
    /// Which of a sector is drawn: `ALL`, `BODY` or `CONTENT`.
    part: u8,
}

const ALL: u8 = 0;
const BODY: u8 = 1;
const CONTENT: u8 = 2;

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
        let r = HUB - 6.0;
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
        let key = (text.to_owned(), font.to_bits(), medium);
        let (layout, width, baseline) = match self.painter.labels.get(&key) {
            Some(label) => label.clone(),
            None => {
                let layout = self
                    .painter
                    .layout(&plain(text), false, font, medium, 1000.0)?;
                let (width, baseline) = measure(&layout)?;
                let label = (layout, width, baseline);
                self.painter.labels.insert(key, label.clone());
                label
            }
        };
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
        let (name, stand_in) = name.split_once('|').unwrap_or((name, "AppWindow"));
        let name = match picture_icon::id(name) {
            Some(id) if self.picture(id, (x, y), side, opacity, local) => return Ok(()),
            Some(_) => stand_in,
            None => name,
        };
        let find = |wanted: &str| ICONS.iter().find(|(name, _)| *name == wanted);
        let Some((_, shapes)) = find(name).or_else(|| find("Circle")) else {
            return Ok(());
        };
        let k = side / 24.0;
        self.transform(chain(
            [k, 0.0, 0.0, k, x - side / 2.0, y - side / 2.0],
            local,
        ));
        if self.stored(name, colour, opacity)? {
            self.transform(local);
            return Ok(());
        }
        let round = self.painter.round.clone();
        for shape in *shapes {
            let brush = self.colour(colour, opacity);
            match *shape {
                Shape::Circle(cx, cy, r) => {
                    // SAFETY: drawing on our own target.
                    unsafe {
                        self.target
                            .DrawEllipse(&circle(cx, cy, r), brush, 2.0, &round)
                    };
                }
                Shape::Rect(left, top, width, height, corner) => {
                    let rect = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left,
                            top,
                            right: left + width,
                            bottom: top + height,
                        },
                        radiusX: corner,
                        radiusY: corner,
                    };
                    // SAFETY: drawing on our own target.
                    unsafe { self.target.DrawRoundedRectangle(&rect, brush, 2.0, &round) };
                }
                Shape::Path(d) => {
                    let path = match self.painter.paths.get(d) {
                        Some(path) => path.clone(),
                        None => {
                            let path = self.path(|sink| trace(sink, &svg::parse(d)))?;
                            self.painter.paths.insert(d, path.clone());
                            path
                        }
                    };
                    // SAFETY: drawing on our own target.
                    unsafe {
                        self.target
                            .DrawGeometry(&path, self.colour(colour, opacity), 2.0, &round)
                    };
                }
            }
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
        let large = shape.outer.large;
        let body = self.path(|sink| {
            // SAFETY: a figure is begun before segments are added to it, and ended.
            unsafe {
                sink.BeginFigure(point_of!(shape.outer.start), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddArc(&arc(shape.outer.end, shape.outer.r as f32, true, large));
                sink.AddLine(point_of!(shape.inner.start));
                sink.AddArc(&arc(shape.inner.end, shape.inner.r as f32, false, large));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        })?;
        let hue = match colours.contrast {
            Some(_) => colours.text,
            None => rgb(drawn.hue),
        };
        let Some(item) = drawn.item else {
            if self.part == CONTENT {
                return Ok(());
            }
            let edge = match colours.contrast {
                Some(_) => colours.text,
                None => colours.groove,
            };
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .FillGeometry(&body, self.colour(colours.disc, opacity), None);
                self.target
                    .DrawGeometry(&body, self.colour(edge, opacity), 1.0, None);
            }
            return Ok(());
        };
        let hue = match (item.icon.as_str(), colours.contrast) {
            ("+", None) => colours.sub,
            _ => hue,
        };
        // A contrast theme changes at once; the other colours fade.
        let (fill, edge, ink) = match (drawn.selected, colours.contrast) {
            (true, Some((highlight, on))) => (highlight, highlight, on),
            (false, Some(_)) => (colours.disc, hue, hue),
            (_, None) => (
                mix(colours.disc, selected_fill(hue, colours.disc), lit),
                mix(hue, colours.text, lit),
                mix(hue, colours.text, lit),
            ),
        };
        let off = item.off.is_some();
        // Highlighted or not, it has no colour: the outline alone says where the highlight is.
        let (fill, edge, ink) = match off {
            true if drawn.selected => (colours.disc, colours.text, colours.dim),
            true => (colours.disc, colours.dim, colours.dim),
            false => (fill, edge, ink),
        };
        let rim = self.path(|sink| {
            // SAFETY: as above.
            unsafe {
                sink.BeginFigure(point_of!(shape.rim.start), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddArc(&arc(shape.rim.end, shape.rim.r as f32, true, large));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        })?;
        let width = match colours.contrast {
            Some(_) if drawn.selected => 5.0,
            Some(_) => 2.0,
            None => 2.0 + 3.0 * lit,
        };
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
                if colours.contrast.is_some() {
                    self.target
                        .DrawGeometry(&body, self.colour(colours.text, opacity), 1.0, None);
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
        let place = place_of(drawn, item);
        // The line of the thin ring turns along the arc.
        let upright = chain(about((place.x, place.icon_y), 1.0, place.turn), upright);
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
            ink,
            opacity,
        )
    }
}

fn mix(from: D2D1_COLOR_F, to: D2D1_COLOR_F, by: f32) -> D2D1_COLOR_F {
    let channel = |a: f32, b: f32| a + (b - a) * by;
    D2D1_COLOR_F {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

/// How far a sector is lit.
fn lit(drawn: &Drawn<'_>, key: Lit, pose: &Pose) -> f32 {
    let moving = pose.lit.iter().flatten().find(|l| l.0 == key);
    let whole = if drawn.selected { 1.0 } else { 0.0 };
    moving.map_or(whole, |l| l.1)
}

/// The pages and rings, from the oldest to the newest.
fn menu(canvas: &mut Canvas<'_>, state: &State, pose: &Pose, colours: &Colours) -> Result<()> {
    let still = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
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

fn slot_angle(slot: usize, count: usize) -> f64 {
    360.0 / count.max(1) as f64 * slot as f64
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
        let mid = (drawn.a.0 + drawn.a.1) / 2.0;
        let away = (from - mid + 180.0).rem_euclid(360.0) - 180.0;
        let turned = away as f32 * 0.65 * (1.0 - out);
        let local = about_centre(0.92 + 0.08 * out, turned);
        let upright = drawn.item.map_or(local, |item| {
            let place = place_of(drawn, item);
            let (x, y) = (place.x, (place.icon_y + place.text_y) / 2.0);
            let [a, b, c, d, e, f] = local;
            [
                1.0,
                0.0,
                0.0,
                1.0,
                a * x + c * y + e - x,
                b * x + d * y + f - y,
            ]
        });
        // A ring on its way back has nothing that slides.
        let (dx, dy) = pose
            .and_then(|_| canvas.shift.get(8 + i).copied())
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

/// Where a sector's icon and label go.
pub struct Place {
    /// The middle of the icon.
    pub x: f32,
    pub icon_y: f32,
    /// The middle of the label and its baseline, before the turn about the icon.
    pub text_x: f32,
    pub text_y: f32,
    /// Degrees clockwise.
    pub turn: f32,
    pub font: f32,
    pub icon: f32,
    pub label: String,
}

fn place_of(drawn: &Drawn<'_>, item: &ViewItem) -> Place {
    if drawn.r.1 == THIN {
        let mut label = outer_text(item);
        let mut line = thin_line(drawn.a.0, drawn.a.1, label_width(&label));
        if line.chars < label_width(&label) {
            label = match line.chars {
                0 => String::new(),
                fit => clip(&label, fit),
            };
            line = thin_line(drawn.a.0, drawn.a.1, label_width(&label));
        }
        Place {
            x: line.x as f32,
            icon_y: line.y as f32,
            text_x: line.text_x as f32,
            text_y: line.text_y as f32,
            turn: line.turn as f32,
            font: THIN_FONT as f32,
            icon: THIN_ICON as f32,
            label,
        }
    } else if drawn.gap > 2.0 {
        let label = outer_text(item);
        let at = outer_label(drawn.a.0, drawn.a.1, label_width(&label));
        Place {
            x: at.x as f32,
            icon_y: at.icon_y as f32,
            text_x: at.x as f32,
            text_y: at.text_y as f32,
            turn: 0.0,
            font: at.font as f32,
            icon: ICON as f32,
            label,
        }
    } else {
        let (r0, r1) = drawn.r;
        let (x, y) = pt((r0 + r1) / 2.0 + r1 * 0.03, (drawn.a.0 + drawn.a.1) / 2.0);
        Place {
            x: x as f32,
            icon_y: y as f32 - 10.0,
            text_x: x as f32,
            text_y: y as f32 + 18.0,
            turn: 0.0,
            font: 13.0,
            icon: 24.0,
            label: item.label.clone(),
        }
    }
}

/// The sectors of the slots, and of the open ring.
fn sectors(state: &State) -> (Vec<Drawn<'_>>, Vec<Drawn<'_>>) {
    let items: Vec<_> = shown(state)
        .iter()
        .map(|s| s.as_ref().map(|s| s.item))
        .collect();
    let on = state.on.filter(|_| state.kid.is_none());
    let slots = slot_sectors(&items, state.ring, on);
    let kids = state.ring.map_or_else(Vec::new, |ring| {
        ring_sectors(&items, ring, state.sub, state.kid)
    });
    (slots, kids)
}

fn shave(n: usize) -> f64 {
    if n > 1 { 0.0 } else { 0.05 }
}

fn slot_sectors<'a>(
    items: &[Option<&'a ViewItem>],
    ring: Option<usize>,
    on: Option<usize>,
) -> Vec<Drawn<'a>> {
    let count = items.len();
    let width = 360.0 / count as f64;
    items
        .iter()
        .enumerate()
        .map(|(i, &item)| Drawn {
            item,
            hue: HUE[i % HUE.len()],
            selected: Some(i) == ring || Some(i) == on,
            r: (HUB + 4.0, R),
            a: (
                (i as f64 - 0.5) * width,
                (i as f64 + 0.5) * width - shave(count),
            ),
            gap: if count > 1 { 1.5 } else { 0.0 },
            anchor: false,
        })
        .collect()
}

fn ring_sectors<'a>(
    items: &[Option<&'a ViewItem>],
    ring: usize,
    sub: Option<usize>,
    kid: Option<usize>,
) -> Vec<Drawn<'a>> {
    let Some((held, fan)) = fan_of(items, ring, sub) else {
        return Vec::new();
    };
    let n = held.len();
    // The child whose options are showing keeps the plain colour: the shades are for them.
    let first = usize::from(sub.is_some());
    let outer = if sub.is_some() { THIN } else { OUTER };
    held.into_iter()
        .enumerate()
        .map(|(i, item)| Drawn {
            item: Some(item),
            hue: match i.checked_sub(first) {
                Some(at) => shade(ring, at, n - first),
                None => HUE[ring % HUE.len()],
            },
            selected: Some(i) == kid || (sub.is_some() && i == 0),
            r: (geometry::G, outer),
            a: (
                fan.start + (i as f64 - 0.5) * fan.width,
                fan.start + (i as f64 + 0.5) * fan.width - shave(n),
            ),
            gap: 5.0,
            anchor: sub.is_some() && i == 0,
        })
        .collect()
}

/// Where each sector on screen puts its label, for the tests of this module and of the e2e
/// state line.
#[cfg(any(test, feature = "e2e"))]
pub fn places(state: &State) -> (Vec<Option<Place>>, Vec<Place>) {
    let (slots, kids) = sectors(state);
    let of = |d: &Drawn<'_>| d.item.map(|item| place_of(d, item));
    (
        slots.iter().map(of).collect(),
        kids.iter().filter_map(of).collect(),
    )
}

fn circle(x: f32, y: f32, r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: point!(x, y),
        radiusX: r,
        radiusY: r,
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
                paths: HashMap::new(),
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
        let still = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut canvas = Canvas {
            painter: self,
            pictures: surface.pictures.clone(),
            scale: 1.0,
            base: still,
            target,
            brush,
            own: &surface.own,
            system: crate::own_icons::high_contrast(),
            shift: [(0.0, 0.0); 16],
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
        self.paths = HashMap::new();
        self.labels = HashMap::new();
    }

    fn format(&mut self, ui: bool, font: f32, medium: bool) -> Result<IDWriteTextFormat> {
        let key = (ui, font as u32, medium);
        if let Some(format) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let weight = if medium {
            DWRITE_FONT_WEIGHT_MEDIUM
        } else {
            DWRITE_FONT_WEIGHT_REGULAR
        };
        // SAFETY: the names are constant, null-terminated strings.
        let format = unsafe {
            self.write.CreateTextFormat(
                if ui { self.ui_font } else { self.wheel_font },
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

    fn note_box(&mut self, text: &str, undo: bool) -> Result<NoteBox> {
        let layout = self.layout(&plain(text), true, NOTE_FONT, false, NOTE_SIDE)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: plain COM calls on our own layout.
        unsafe {
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            layout.SetLineSpacing(
                DWRITE_LINE_SPACING_METHOD_UNIFORM,
                NOTE_LINE,
                NOTE_LINE * 0.76,
            )?;
            layout.GetMetrics(&mut metrics)?;
        }
        let button = if undo {
            let label = self.layout("Undo", true, NOTE_FONT, false, 1000.0)?;
            // Padding 6 x 18 and a border of 1.
            Some((measure(&label)?.0 + 38.0, NOTE_LINE + 14.0))
        } else {
            None
        };
        let total = metrics.height + button.map_or(0.0, |(_, h)| h + NOTE_GAP);
        let c = C as f32;
        let top = c - total.min(NOTE_SIDE) / 2.0;
        Ok(NoteBox {
            text: layout,
            top,
            button: button.map(|(w, h)| {
                let button_top = top + metrics.height + NOTE_GAP;
                D2D_RECT_F {
                    left: c - w / 2.0,
                    top: button_top,
                    right: c + w / 2.0,
                    bottom: button_top + h,
                }
            }),
        })
    }

    /// The Undo button of the note on screen as `[left, top, right, bottom]` in wheel units.
    pub fn undo_button(&mut self, state: &State) -> Option<[f32; 4]> {
        let note = note_of(state).filter(|note| note.undo)?;
        let rect = self.note_box(&note.text, true).ok()?.button?;
        Some([rect.left, rect.top, rect.right, rect.bottom])
    }

    /// Draws the wheel of `state` over the whole of `surface`.
    pub fn draw(
        &mut self,
        surface: &Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
    ) -> Result<()> {
        self.draw_shifted(surface, state, frame, colours, [(0.0, 0.0); 16])
    }

    /// `draw` with items away from their places, for the settings, where they slide.
    pub fn draw_shifted(
        &mut self,
        surface: &Surface,
        state: &State,
        frame: Frame,
        colours: &Colours,
        shift: [(f32, f32); 16],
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
    let still = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    canvas.transform(still);
    // Barely there, but Windows gives the mouse to any pixel that is not fully clear: the gaps
    // between ring and slots belong to the wheel.
    let reach = if state.ring.is_some() || frame.pose.closing.is_some() {
        OUTER + 2.0
    } else {
        R + 4.0
    };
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
        let boxed = canvas.painter.note_box(&note.text, note.undo)?;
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
        if let Some(rect) = boxed.button {
            let radius = (rect.bottom - rect.top) / 2.0;
            let pill = |grow: f32| D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left - grow,
                    top: rect.top - grow,
                    right: rect.right + grow,
                    bottom: rect.bottom + grow,
                },
                radiusX: radius + grow,
                radiusY: radius + grow,
            };
            // SAFETY: drawing on our own target.
            unsafe {
                canvas.target.DrawRoundedRectangle(
                    &pill(-0.5),
                    canvas.colour(colours.text, 1.0),
                    1.0,
                    None,
                );
                if frame.undo_focused {
                    canvas.target.DrawRoundedRectangle(
                        &pill(2.0),
                        canvas.colour(colours.text, 1.0),
                        2.0,
                        None,
                    );
                }
            }
            let baseline = rect.top + 7.0 + NOTE_LINE * 0.76;
            let label = canvas
                .painter
                .layout("Undo", true, NOTE_FONT, false, 1000.0)?;
            let (width, ascent) = measure(&label)?;
            // SAFETY: drawing on our own target.
            unsafe {
                canvas.target.DrawTextLayout(
                    point!(C as f32 - width / 2.0, baseline - ascent),
                    &label,
                    canvas.colour(colours.text, 1.0),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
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
    let [top, middle, low] = hub_text(state);
    let c = C as f32;
    canvas.text(&top, (c, c - 16.0), 13.0, false, colours.sub, 1.0)?;
    canvas.text(&middle, (c, c + 6.0), 18.0, true, colours.text, 1.0)?;
    // "… for more" is wider than the hub at that height, so it takes a second line.
    let (low, more) = match low.strip_suffix(" for more") {
        Some(low) => (low, "for more"),
        None => (low.as_str(), ""),
    };
    canvas.text(low, (c, c + 27.0), 13.0, false, colours.sub, 1.0)?;
    canvas.text(more, (c, c + 42.0), 13.0, false, colours.sub, 1.0)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use whirl_core::defaults::defaults;
    use whirl_core::view::{Context, config_session};
    use whirl_core::wheel_state::Key;
    use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
        GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
        WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };

    use whirl_core::config::{Action, Body, Slot};
    use whirl_core::geometry::Hit;

    use super::*;
    use crate::motion::{Motion, View};

    /// The everyday wheel after `keys`.
    fn wheel(keys: &[Key]) -> State {
        let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
        let mut state = step(State::default(), Event::Model(model)).0;
        for &key in keys {
            state = step(state, Event::Key { key, repeat: false }).0;
        }
        state
    }

    fn render(painter: &mut Painter, state: &State, size: u32) -> Surface {
        let surface = painter.surface(size).expect("surface");
        painter
            .draw(&surface, state, Frame::default(), &Colours::slate())
            .expect("draw");
        surface
    }

    #[test]
    fn draws_the_right_colours_at_each_scale() {
        let mut painter = Painter::new().expect("painter");
        let state = wheel(&[]);
        for size in [520u32, 780, 1040] {
            let surface = render(&mut painter, &state, size);
            let at = |x: f32, y: f32| {
                let k = size as f32 / 520.0;
                surface.pixel((x * k) as u32, (y * k) as u32)
            };
            assert_eq!(at(2.0, 2.0), [0; 4], "outside is clear at {size}");
            // Between the disc and the edge of the click area: all but clear.
            assert_eq!(at(260.0, 260.0 - 174.5)[3], 1, "gap at {size}");
            assert_eq!(at(260.0, 260.0 - 215.0), [0; 4], "no ring at {size}");
            assert_eq!(at(204.0, 260.0), [0x07, 0x06, 0x06, 255], "hub at {size}");
            let disc = at(260.0 + 100.0, 260.0 - 100.0);
            assert_eq!(disc[3], 255);
            assert!(disc[2].abs_diff(0x1d) <= 8, "disc {disc:?} at {size}");
            // The rim of the first slot, in its hue #f2b632.
            let rim = at(260.0, 260.0 - 171.0);
            assert!(
                rim[2] > 200 && rim[1] > 140 && rim[0] < 100,
                "rim {rim:?} at {size}"
            );
        }
    }

    #[test]
    fn an_open_ring_is_drawn_and_takes_the_mouse() {
        let mut painter = Painter::new().expect("painter");
        let surface = render(&mut painter, &wheel(&[Key::Right, Key::Up]), 520);
        // The middle of the ring's gap and, far from the ring, the widened click area.
        assert_eq!(surface.pixel(260, 260 - 175)[3], 1);
        assert_eq!(surface.pixel(260, 260 + 220)[3], 1);
        assert_eq!(surface.pixel(2, 2), [0; 4]);
        assert_eq!(surface.pixel(260, 260 - 245)[3], 255);
    }

    #[test]
    fn every_label_of_the_default_menu_fits_its_slot() {
        let mut painter = Painter::new().expect("painter");
        let cfg = defaults();
        let mut bad = Vec::new();
        let contexts = [Context::Everyday, Context::Text, Context::App("code.exe")];
        for context in contexts {
            let model = config_session(&cfg, context, 1, Mode::Hotkey).model;
            for set in 0..model.sets.len() {
                for ring in 0..model.sets[set].slots.len() {
                    let mut state = step(State::default(), Event::Model(model.clone())).0;
                    state.set = set;
                    state.ring = Some(ring);
                    let (slots, kids) = places(&state);
                    let outer = kids.iter().map(|place| (place, true));
                    for (place, outer) in slots.iter().flatten().map(|p| (p, false)).chain(outer) {
                        let layout = painter
                            .layout(&place.label, false, place.font, false, 1000.0)
                            .expect("layout");
                        let width = measure(&layout).expect("metrics").0;
                        let c = C as f32;
                        let fits = if outer {
                            // The place was chosen for this width.
                            width <= label_width(&place.label) as f32 * 0.6 * place.font + 1.0
                        } else {
                            [-0.5, 0.5].iter().all(|side| {
                                let (x, y) = (place.x + width * side, place.text_y);
                                let r = (x - c).hypot(y - c);
                                r > HUB as f32 && r < R as f32
                            })
                        };
                        if !fits {
                            bad.push(format!("{}: {width}", place.label));
                        }
                    }
                }
            }
        }
        assert_eq!(bad, Vec::<String>::new());
    }

    #[test]
    fn text_with_breaks_and_overrides_is_drawn_plain() {
        assert_eq!(
            plain("a\r\nb\u{2028}\u{2029}\u{202e}c\u{2066}"),
            "a  b   c "
        );
        let mut state = wheel(&[]);
        let model = state.model.as_mut().expect("model");
        let item = model.sets[0].slots[0].as_mut().expect("slot");
        item.label = "two\nlines".to_owned();
        render(&mut Painter::new().expect("painter"), &state, 520);
    }

    #[test]
    fn every_icon_of_the_default_menu_is_in_the_table() {
        let model = config_session(&defaults(), Context::Everyday, 1, Mode::Hotkey).model;
        for item in model.sets.iter().flat_map(|s| s.slots.iter().flatten()) {
            for item in std::iter::once(item).chain(item.children.iter().flatten()) {
                assert!(
                    ICONS.iter().any(|(name, _)| *name == item.icon),
                    "{}",
                    item.icon
                );
            }
        }
    }

    #[test]
    fn the_largest_link_menu_has_its_own_icon_at_every_place() {
        use whirl_core::convert::MenuChoice;
        use whirl_core::links::{menu, parse_listing};

        let mut formats = Vec::new();
        for height in [4320, 2160, 1440, 1080, 720, 480, 360, 240, 144] {
            for codec in ["avc1", "vp09"] {
                formats.push(format!(
                    r#"{{"format_id":"{codec}-{height}","vcodec":"{codec}","acodec":"none","height":{height}}}"#
                ));
            }
        }
        for codec in ["mp4a", "opus", "mp3"] {
            formats.push(format!(
                r#"{{"format_id":"{codec}","vcodec":"none","acodec":"{codec}","abr":320}}"#
            ));
        }
        let subtitles: Vec<String> = ('a'..='j').map(|l| format!(r#""x{l}":[]"#)).collect();
        let json = format!(
            r#"{{"formats":[{}],"subtitles":{{{}}}}}"#,
            formats.join(","),
            subtitles.join(",")
        );
        let (menu, _) = menu(&parse_listing(&json).expect("listing"), "en");

        fn check(siblings: &[(&str, Option<&str>)]) {
            let mut seen = Vec::new();
            for (label, icon) in siblings {
                let icon = icon.expect(label);
                assert!(ICONS.iter().any(|(name, _)| *name == icon), "{icon}");
                assert!(!seen.contains(&icon), "{label} repeats {icon}");
                seen.push(icon);
            }
        }
        fn ring(choices: &[MenuChoice]) {
            let siblings: Vec<_> = choices
                .iter()
                .map(|c| (c.label.as_str(), c.icon.as_deref()))
                .collect();
            check(&siblings);
            choices.iter().for_each(|c| ring(&c.options));
        }
        let items = &menu.pages[0].items;
        let top: Vec<_> = items
            .iter()
            .map(|i| (i.label.as_str(), Some(i.icon.as_str())))
            .collect();
        check(&top);
        items.iter().for_each(|i| ring(&i.options));
        // Eight heights, the original and six rates, eight languages.
        let sizes: Vec<_> = items.iter().map(|i| i.options.len()).collect();
        assert_eq!(sizes, [0, 3, 3, 8]);
        assert_eq!(items[1].options[0].options.len(), 8);
        assert_eq!(items[2].options[0].options.len(), 7);
    }

    fn imaging() -> IWICImagingFactory {
        // SAFETY: plain COM calls on this test's thread.
        unsafe {
            // Already done on a reused thread, which is fine.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC")
        }
    }

    /// The premultiplied pixels of a 520 x 520 picture.
    fn read(path: &Path) -> Vec<u8> {
        let mut pixels = vec![0; 520 * 520 * 4];
        // SAFETY: the buffer holds the whole picture.
        unsafe {
            let factory = imaging();
            let decoder = factory
                .CreateDecoderFromFilename(
                    &HSTRING::from(path),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .expect("decoder");
            let converter = factory.CreateFormatConverter().expect("converter");
            converter
                .Initialize(
                    &decoder.GetFrame(0).expect("frame"),
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .expect("convert");
            converter
                .CopyPixels(std::ptr::null(), 520 * 4, &mut pixels)
                .expect("pixels");
        }
        pixels
    }

    /// Writes pictures next to each other, over mid grey.
    fn write_row(path: &Path, pictures: &[&[u8]]) {
        let (width, height) = (520 * pictures.len() as u32, 520u32);
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..520usize {
            for picture in pictures {
                for pixel in picture[y * 520 * 4..(y + 1) * 520 * 4].as_chunks::<4>().0 {
                    let under = 255 - u16::from(pixel[3]);
                    for &channel in &pixel[..3] {
                        pixels.push((u16::from(channel) + under * 128 / 255).min(255) as u8);
                    }
                    pixels.push(255);
                }
            }
        }
        write_png(path, width, height, &pixels);
    }

    fn write_png(path: &Path, width: u32, height: u32, pixels: &[u8]) {
        // SAFETY: the buffer holds `height` rows of `width` pixels.
        unsafe {
            let factory = imaging();
            let stream = factory.CreateStream().expect("stream");
            stream
                .InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)
                .expect("file");
            let encoder = factory
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
                .expect("encoder");
            encoder
                .Initialize(&stream, WICBitmapEncoderNoCache)
                .expect("start");
            let (mut frame, mut options) = (None, None);
            encoder
                .CreateNewFrame(&mut frame, &mut options)
                .expect("frame");
            let frame = frame.expect("frame");
            frame.Initialize(options.as_ref()).expect("start frame");
            frame.SetSize(width, height).expect("size");
            let mut format = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut format).expect("format");
            frame.WritePixels(height, width * 4, pixels).expect("write");
            frame.Commit().expect("end frame");
            encoder.Commit().expect("end");
        }
    }

    /// The test wheel three levels deep, after `events`.
    fn three_levels(events: &[Event]) -> State {
        let menu = crate::wheel::fake::three_levels();
        let model = whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
        let mut state = step(State::default(), Event::Model(model.model)).0;
        for event in events {
            state = step(state, event.clone()).0;
        }
        state
    }

    fn contrast(a: D2D1_COLOR_F, b: D2D1_COLOR_F) -> f32 {
        let light = |c: D2D1_COLOR_F| {
            let linear = |v: f32| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn a_dimmed_entry_keeps_three_to_one() {
        let colours = Colours::slate();
        assert!(contrast(colours.dim, colours.disc) >= 3.0);
    }

    #[test]
    fn the_third_level_and_loading_are_drawn() {
        let ringed = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
        let second = three_levels(&ringed);
        let third = [&ringed[..], &[Event::DwellChild(1)]].concat();
        let third = three_levels(&third);
        let off = [
            &ringed[..],
            &[Event::DwellChild(1), Event::Hover(Hit::Child(3))],
        ]
        .concat();
        let off = three_levels(&off);
        let (before, after) = (places(&second).1, places(&third).1);
        assert_eq!(
            after.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["4x", "Photo", "Anime", "Sharp"]
        );
        // The child stays at its angle, and the ring is the thin one.
        let (was, is) = (sectors(&second).1, sectors(&third).1);
        assert!((is[0].a.0 - was[1].a.0).abs() < 1e-9);
        assert_eq!((was[1].r.1, is[0].r.1), (OUTER, THIN));
        assert!(before.iter().all(|p| p.turn == 0.0));

        let mut loading = three_levels(&[]);
        if let Some(model) = loading.model.as_mut() {
            model.sets.clear();
            model.loading = Some("Asking the site...".to_owned());
        }
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        for (name, state) in [
            ("second-level", &second),
            ("third-level", &third),
            ("unavailable", &off),
            ("loading", &loading),
        ] {
            for size in [520u32, 780] {
                let surface = render(&mut painter, state, size);
                write_png(
                    &out.join(format!("{name}-{size}.png")),
                    size,
                    size,
                    surface.pixels(),
                );
            }
        }
        // As many frames as a fan takes to open, the best of five rounds.
        let surface = painter.surface(520).expect("surface");
        let median = (0..5)
            .map(|_| {
                let mut times: Vec<_> = (0..30)
                    .map(|_| {
                        let began = std::time::Instant::now();
                        painter
                            .draw(&surface, &off, Frame::default(), &Colours::slate())
                            .expect("draw");
                        began.elapsed()
                    })
                    .collect();
                times.sort();
                times[times.len() / 2]
            })
            .min()
            .expect("rounds");
        println!("third level: median {median:?}");
        assert!(median < std::time::Duration::from_millis(6), "{median:?}");
    }

    /// The upscale rings with the real names, a grey amount and a run.
    #[test]
    fn the_upscale_rings_are_drawn() {
        let amount = |amount: &str, size: &str, off: Option<&str>| {
            let models = ["Photo", "Drawings", "Fast", "Fidelity"]
                .map(|name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}));
            serde_json::json!({
                "id": amount, "label": amount, "note": size, "off": off, "options": models
            })
        };
        let too_large = Some("Too large: at most 268 MP");
        let menu = serde_json::json!({"pages": [{"title": "Tools", "items": [{
            "id": "upscale", "label": "Upscale", "icon": "Sparkles", "choose": true,
            "options": [
                amount("2x", "8000 x 6000", None),
                amount("4x", "16000 x 12000", None),
                amount("8x", "32000 x 24000", too_large),
                amount("16x", "64000 x 48000", too_large),
            ]
        }]}]});
        let menu: whirl_core::convert::Menu = serde_json::from_value(menu).expect("menu");
        let drawn = |events: &[Event]| {
            let model =
                whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
            let mut state = step(State::default(), Event::Model(model.model)).0;
            for event in events {
                state = step(state, event.clone()).0;
            }
            state
        };
        let amounts = [Event::Hover(Hit::Slot(0)), Event::Dwell(0)];
        let models = [&amounts[..], &[Event::DwellChild(1)]].concat();
        let grey = [&amounts[..], &[Event::Hover(Hit::Child(2))]].concat();
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        for (name, state) in [
            ("upscale-1-entry", drawn(&[Event::Hover(Hit::Slot(0))])),
            ("upscale-2-amounts", drawn(&amounts)),
            ("upscale-3-models", drawn(&models)),
            ("upscale-4-too-large", drawn(&grey)),
            ("upscale-5-progress", drawn(&[Event::Progress(0.42)])),
        ] {
            let surface = render(&mut painter, &state, 780);
            write_png(&out.join(format!("{name}.png")), 780, 780, surface.pixels());
        }
    }

    /// The second level of two slots and the third from the top, right, bottom and left, dark
    /// and light, for a person to look at.
    #[test]
    fn the_shades_and_the_thin_ring_are_drawn() {
        let entry = |slot: usize| {
            let amounts = ["1x", "2x", "3x", "4x", "6x", "8x"].map(|amount| {
                let models = ["Photo", "Drawings", "Fast", "Fidelity"].map(
                    |name| serde_json::json!({"id": format!("{amount}:{name}"), "label": name}),
                );
                serde_json::json!({"id": amount, "label": amount, "options": models})
            });
            serde_json::json!({
                "id": format!("up{slot}"), "label": "Upscale", "icon": "Sparkles",
                "choose": true, "options": amounts
            })
        };
        let entries: Vec<_> = (0..8).map(entry).collect();
        let menu = serde_json::json!({"pages": [{"title": "Tools", "items": entries}]});
        let menu: whirl_core::convert::Menu = serde_json::from_value(menu).expect("menu");
        // The app has no light theme of its own: Windows' light contrast theme stands for one.
        let light = Colours {
            disc: rgb(0xffffff),
            hub: rgb(0xffffff),
            text: rgb(0x000000),
            sub: rgb(0x000000),
            groove: D2D1_COLOR_F::default(),
            rim: rgb(0x000000),
            dim: rgb(0x600000),
            contrast: Some((rgb(0x37006e), rgb(0xffffff))),
        };
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        for (theme, colours) in [("dark", Colours::slate()), ("light", light)] {
            for (name, slot, third) in [
                ("shades-slot-top", 0, false),
                ("shades-slot-right", 2, false),
                ("thin-top", 0, true),
                ("thin-right", 2, true),
                ("thin-bottom", 4, true),
                ("thin-left", 6, true),
            ] {
                let model =
                    whirl_core::view::convert_session(&menu, "photo.jpg".into(), 1, Mode::Hotkey);
                let mut state = step(State::default(), Event::Model(model.model)).0;
                state = step(state, Event::Hover(Hit::Slot(slot))).0;
                state = step(state, Event::Dwell(slot)).0;
                if third {
                    state = step(state, Event::DwellChild(1)).0;
                }
                assert_eq!(state.sub.is_some(), third, "{name}");
                let surface = painter.surface(780).expect("surface");
                painter
                    .draw(&surface, &state, Frame::default(), &colours)
                    .expect("draw");
                write_png(
                    &out.join(format!("{name}-{theme}.png")),
                    780,
                    780,
                    surface.pixels(),
                );
            }
        }
    }

    /// Six moments of a ring opening and of a page turning, for a person to look at.
    #[test]
    fn motion_pictures() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/motion");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        let start = std::time::Instant::now();
        for (name, keys, times) in [
            ("ring", &[Key::Char('1')][..], [0, 20, 40, 65, 95, 130]),
            ("page", &[Key::PageDown][..], [0, 25, 50, 75, 110, 150]),
        ] {
            let (before, after) = (wheel(&[]), wheel(keys));
            let view = |s: &State| View {
                set: s.set,
                ring: s.ring,
                sub: None,
                lit: None,
            };
            let mut motion = Motion::default();
            motion.frame(start, Some(1), view(&before), 1.0);
            motion.frame(start, Some(1), view(&after), 1.0);
            for ms in times {
                let now = start + std::time::Duration::from_millis(ms);
                let (pose, _) = motion.frame(now, Some(1), view(&after), 1.0);
                let surface = painter.surface(520).expect("surface");
                let frame = Frame {
                    pose,
                    ..Frame::default()
                };
                painter
                    .draw(&surface, &after, frame, &Colours::slate())
                    .expect("draw");
                let picture = surface.pixels();
                write_row(&out.join(format!("{name}-{ms:03}.png")), &[picture]);
            }
        }
    }

    /// Eight own icons of the largest size that may be stored, through a page turn.
    #[test]
    fn a_page_turn_of_heavy_own_icons_takes_under_6_ms_a_frame() {
        let dir = crate::converter::tests::Temp::new("paint-heavy");
        let names: Vec<String> = (0..8)
            .map(|icon| {
                // A wavy ring of as many curves as 64 KB hold.
                let at = |i: f32| {
                    let angle = i / 2400.0 * std::f32::consts::TAU;
                    let r = 8.0 + 3.0 * (angle * (20 + icon) as f32).sin();
                    format!("{:.2} {:.2}", 12.0 + r * angle.cos(), 12.0 + r * angle.sin())
                };
                let mut d = format!("M{}", at(0.0));
                let mut i = 0.0;
                while d.len() < 63_000 {
                    d += &format!("C{} {} {}", at(i + 0.33), at(i + 0.66), at(i + 1.0));
                    i += 1.0;
                }
                let id = format!("{icon:016x}");
                let json = format!(
                    r##"{{"v":1,"own":false,"paths":[{{"d":"{d}Z","rule":"nonzero","color":"#000000","alpha":1}}]}}"##
                );
                dir.file(&format!("{id}.json"), json.as_bytes());
                format!("own:{id}")
            })
            .collect();
        let heavy = |keys: &[Key]| {
            let mut state = wheel(keys);
            let model = state.model.as_mut().expect("model");
            for set in &mut model.sets {
                for (item, name) in set.slots.iter_mut().flatten().zip(names.iter().cycle()) {
                    item.icon.clone_from(name);
                }
            }
            state
        };
        let (before, after) = (heavy(&[]), heavy(&[Key::PageDown]));
        let view = |s: &State| View {
            set: s.set,
            ring: s.ring,
            sub: None,
            lit: None,
        };
        let mut painter = Painter::new().expect("painter");
        painter.own_dir = Some(dir.path().to_path_buf());
        let surface = render(&mut painter, &before, 520);
        let mut turn = || {
            let start = std::time::Instant::now();
            let mut motion = Motion::default();
            motion.frame(start, Some(1), view(&before), 1.0);
            motion.frame(start, Some(1), view(&after), 1.0);
            let mut times: Vec<std::time::Duration> = (0..=30)
                .map(|step| {
                    let now = start + std::time::Duration::from_millis(step * 5);
                    let (pose, _) = motion.frame(now, Some(1), view(&after), 1.0);
                    let frame = Frame {
                        pose,
                        ..Frame::default()
                    };
                    let began = std::time::Instant::now();
                    painter
                        .draw(&surface, &after, frame, &Colours::slate())
                        .expect("draw");
                    began.elapsed()
                })
                .collect();
            times.sort();
            (times[times.len() / 2], times[times.len() - 1])
        };
        // The best of five: other work on the machine only ever adds time.
        let (median, worst) = (0..5).map(|_| turn()).min().expect("rounds");
        println!("heavy page turn: median {median:?}, worst {worst:?}");
        assert!(median < std::time::Duration::from_millis(6), "{median:?}");
    }

    /// Real app icons on a wheel at 100 and 150 %, and what eight pictures add to opening it.
    #[test]
    fn real_app_icons_are_drawn_on_the_wheel() {
        let Some(exe) = crate::auto_icons::tests::helper() else {
            eprintln!("no helper built: this runs in CI");
            return;
        };
        let dir = crate::converter::tests::Temp::new("icons-wheel");
        let apps = [
            ("Notepad", "notepad.exe"),
            ("Calc", "calc.exe"),
            ("Explorer", "explorer.exe"),
            ("Terminal", "powershell.exe"),
            ("Edge", "msedge.exe"),
            ("Tasks", "taskmgr.exe"),
            ("Paint", "mspaint.exe"),
            ("Command", "cmd.exe"),
        ];
        let mut built_in = defaults();
        let mut pictures = defaults();
        for (i, (label, target)) in apps.into_iter().enumerate() {
            // A Windows Server has no Paint: its place shows the stand-in of a missing file.
            let icon = if target == "mspaint.exe" {
                "auto:0000000000000000".to_owned()
            } else {
                crate::auto_icons::tests::app_icon(&exe, dir.path(), target)
            };
            let slot = |icon: String| {
                Some(Slot {
                    id: label.to_ascii_lowercase(),
                    label: label.to_owned(),
                    icon,
                    body: Body::Action(Action::Open {
                        target: target.to_owned(),
                    }),
                })
            };
            built_in.sets[0].slots[i] = slot("AppWindow".to_owned());
            pictures.sets[0].slots[i] = slot(icon);
        }
        let model = |config| config_session(config, Context::Everyday, 1, Mode::Hotkey).model;
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        painter.pictures_dir = Some(dir.path().to_owned());
        for (percent, size) in [(100, 520u32), (150, 780)] {
            let surface = painter
                .preview(model(&pictures), 0, None, size, &Colours::slate())
                .expect("draw");
            let mut grey = surface.pixels().to_vec();
            for pixel in grey.as_chunks_mut::<4>().0 {
                let under = 255 - u16::from(pixel[3]);
                for channel in &mut pixel[..3] {
                    *channel = (u16::from(*channel) + under * 128 / 255).min(255) as u8;
                }
                pixel[3] = 255;
            }
            write_png(
                &out.join(format!("app-icons-{percent}.png")),
                size,
                size,
                &grey,
            );
        }
        // Each drawing gets a surface of its own, so the pictures are loaded every time.
        let mut time = |config| {
            let started = std::time::Instant::now();
            painter
                .preview(model(config), 0, None, 780, &Colours::slate())
                .expect("draw");
            started.elapsed().as_secs_f64() * 1000.0
        };
        // In turn, so that a slow moment of the machine hits both.
        // The best of five rounds: other work on the machine only ever adds time.
        let mut round = || {
            let (mut plain, mut with): (Vec<f64>, Vec<f64>) =
                (0..41).map(|_| (time(&built_in), time(&pictures))).unzip();
            plain.sort_by(f64::total_cmp);
            with.sort_by(f64::total_cmp);
            (plain[20], with[20])
        };
        let (plain, with) = (0..5)
            .map(|_| round())
            .fold((f64::MAX, f64::MAX), |best, next| {
                (best.0.min(next.0), best.1.min(next.1))
            });
        println!("wheel with 8 pictures: {with:.2} ms, without: {plain:.2} ms");
        assert!(with - plain <= 3.0, "{with:.2} against {plain:.2} ms");
    }

    /// The pictures in `assets` were taken of the web wheel. Text is smoothed differently by the
    /// two, so a few pixels may differ.
    #[test]
    fn matches_the_web_wheel() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let out = root.join("target/pictures");
        std::fs::create_dir_all(&out).expect("folder");
        let mut painter = Painter::new().expect("painter");
        let mut bad = Vec::new();
        for (name, keys) in [
            ("wheel-full", &[][..]),
            ("ring", &[Key::Right, Key::Up][..]),
        ] {
            let old = read(&root.join(PathBuf::from("assets").join(format!("{name}.png"))));
            let surface = render(&mut painter, &wheel(keys), 520);
            write_row(&out.join(format!("{name}.png")), &[&old, surface.pixels()]);
            let differences = old
                .as_chunks::<4>()
                .0
                .iter()
                .zip(surface.pixels().as_chunks::<4>().0)
                .map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max());
            let (mut sum, mut far) = (0u64, 0u32);
            for worst in differences.flatten() {
                sum += u64::from(worst);
                far += u32::from(worst > 48);
            }
            let mean = sum as f64 / (520.0 * 520.0);
            let share = f64::from(far) / (520.0 * 520.0);
            println!(
                "{name}: mean difference {mean:.2}, far pixels {:.2} %",
                share * 100.0
            );
            if mean > 4.0 || share > 0.025 {
                bad.push(format!("{name}: {mean:.2} {share:.4}"));
            }
        }
        assert_eq!(bad, Vec::<String>::new());
    }
}
