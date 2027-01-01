//! Colours, fonts and themes: slate like the wheel, or the system's own in a contrast theme.

use std::cell::Cell;

use whirl_core::geometry::HUE;
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, MAX_PATH};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_HIGHLIGHT,
    COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DeleteObject, GetSysColor, HBRUSH, HFONT, OUT_DEFAULT_PRECIS, SYS_COLOR_INDEX,
};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx, ReleaseActCtx,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

/// The current Windows control styles for this thread. Without them the controls look like 1995,
/// and only an exe with the right manifest gets them by itself.
pub struct Styles(Option<(HANDLE, usize)>);

impl Styles {
    pub fn activate() -> Self {
        let mut directory = [0u16; MAX_PATH as usize];
        // SAFETY: the buffer is given with its length.
        let length = unsafe { GetSystemDirectoryW(Some(&mut directory)) } as usize;
        let directory = String::from_utf16_lossy(directory.get(..length).unwrap_or_default());
        // shell32 carries a manifest that asks for them.
        let source = HSTRING::from(format!(r"{directory}\shell32.dll"));
        let context = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            // ACTCTX_FLAG_RESOURCE_NAME_VALID
            dwFlags: 0x8,
            lpSource: PCWSTR(source.as_ptr()),
            lpResourceName: PCWSTR(124 as *const u16),
            ..Default::default()
        };
        let mut cookie = 0;
        // SAFETY: the struct and the string outlive the calls.
        unsafe {
            let Ok(handle) = CreateActCtxW(&context) else {
                return Self(None);
            };
            if ActivateActCtx(Some(handle), &mut cookie).is_err() {
                ReleaseActCtx(handle);
                return Self(None);
            }
            // Loading it under the context registers the control classes.
            let _ = LoadLibraryW(w!("comctl32.dll"));
            Self(Some((handle, cookie)))
        }
    }
}

impl Drop for Styles {
    fn drop(&mut self) {
        if let Some((handle, cookie)) = self.0 {
            // SAFETY: activated on this thread, undone once.
            unsafe {
                let _ = DeactivateActCtx(0, cookie);
                ReleaseActCtx(handle);
            }
        }
    }
}

/// `0xRRGGBB` as GDI wants it.
pub fn colour(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff))
}

fn system(index: SYS_COLOR_INDEX) -> COLORREF {
    // SAFETY: only reads a system setting.
    COLORREF(unsafe { GetSysColor(index) })
}

fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the struct is as large as it says.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && (info.dwFlags.0 & HCF_HIGHCONTRASTON.0) != 0
}

fn font(height: i32, weight: i32) -> HFONT {
    // SAFETY: plain GDI object creation; `Look` deletes it.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

#[derive(Clone, Copy)]
pub struct Fonts {
    pub body: HFONT,
    pub heading: HFONT,
    pub title: HFONT,
    pub small: HFONT,
}

/// What the window paints with. Freed with it.
pub struct Look {
    pub contrast: bool,
    pub background: COLORREF,
    pub card: COLORREF,
    pub text: COLORREF,
    pub hint: COLORREF,
    pub error: COLORREF,
    pub background_brush: HBRUSH,
    pub card_brush: HBRUSH,
    dpi: Cell<u32>,
    fonts: Cell<Fonts>,
}

fn fonts(dpi: u32) -> Fonts {
    let px = |v: i32| v * dpi as i32 / 96;
    Fonts {
        body: font(px(15), 400),
        heading: font(px(17), 600),
        title: font(px(24), 600),
        small: font(px(13), 600),
    }
}

fn delete(fonts: Fonts) {
    for font in [fonts.body, fonts.heading, fonts.title, fonts.small] {
        // SAFETY: ours, and no control uses it any more.
        let _ = unsafe { DeleteObject(font.into()) };
    }
}

impl Look {
    pub fn new(dpi: u32) -> Self {
        let contrast = high_contrast();
        let (background, card, text, hint, error) = if contrast {
            let text = system(COLOR_WINDOWTEXT);
            let window = system(COLOR_WINDOW);
            (window, window, text, text, text)
        } else {
            (
                colour(0x060607),
                colour(0x1d1d1f),
                colour(0xf4f4f5),
                colour(0xa5a5ab),
                colour(0xf4655d),
            )
        };
        // SAFETY: plain GDI object creation; `drop` deletes both.
        let (background_brush, card_brush) =
            unsafe { (CreateSolidBrush(background), CreateSolidBrush(card)) };
        Self {
            contrast,
            background,
            card,
            text,
            hint,
            error,
            background_brush,
            card_brush,
            dpi: Cell::new(dpi),
            fonts: Cell::new(fonts(dpi)),
        }
    }

    /// Logical units to pixels.
    pub fn px(&self, v: i32) -> i32 {
        v * self.dpi.get() as i32 / 96
    }

    pub fn dpi(&self) -> u32 {
        self.dpi.get()
    }

    pub fn fonts(&self) -> Fonts {
        self.fonts.get()
    }

    /// Returns the old fonts, to delete once no control has them.
    pub fn rescale(&self, dpi: u32) -> Fonts {
        self.dpi.set(dpi);
        self.fonts.replace(fonts(dpi))
    }

    pub fn discard(old: Fonts) {
        delete(old);
    }

    /// The background, text and bar colours of a row of the slot list.
    pub fn row(&self, index: usize, selected: bool) -> (COLORREF, COLORREF, COLORREF) {
        if self.contrast {
            return if selected {
                let text = system(COLOR_HIGHLIGHTTEXT);
                (system(COLOR_HIGHLIGHT), text, text)
            } else {
                (
                    system(COLOR_BTNFACE),
                    system(COLOR_BTNTEXT),
                    system(COLOR_BTNTEXT),
                )
            };
        }
        let hue = HUE[index % HUE.len()];
        // A third of the hue over the card.
        let mix = |shift: u32| (((hue >> shift) & 0xff) + 2 * ((0x1d1d1f >> shift) & 0xff)) / 3;
        let back = if selected {
            colour((mix(16) << 16) | (mix(8) << 8) | mix(0))
        } else {
            self.card
        };
        (back, self.text, colour(hue))
    }

    /// Dark title bar.
    pub fn frame(&self, window: HWND) {
        if self.contrast {
            return;
        }
        let on = BOOL::from(true);
        // SAFETY: the value is as large as it says.
        let _ = unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const on).cast(),
                size_of::<BOOL>() as u32,
            )
        };
    }

    /// The dark variant of a control's own theme.
    pub fn dark(&self, control: HWND, theme: PCWSTR) {
        if !self.contrast {
            // SAFETY: the name is a constant string.
            let _ = unsafe { SetWindowTheme(control, theme, PCWSTR::null()) };
        }
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        delete(self.fonts.get());
        // SAFETY: ours, deleted once.
        unsafe {
            let _ = DeleteObject(self.background_brush.into());
            let _ = DeleteObject(self.card_brush.into());
        }
    }
}
