use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::HSTRING;

use whirl_app::own_icons::{MAX_IN, TOO_LARGE, file};

use super::*;
use crate::converter::tests::Temp;
use crate::paint::{Painter, rgb};
use crate::svg::{self, Segment};

/// The converter that CI builds beside the tests.
fn helper() -> PathBuf {
    let exe = std::env::current_exe().expect("own path");
    // How deep cargo puts the test program under `target/debug` has changed before.
    exe.ancestors()
        .map(|folder| folder.join("whirl-convert.exe"))
        .find(|helper| helper.is_file())
        .expect("build whirl-convert before this test")
}

const TWO: &str = r##"<svg viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="5" fill="#2563eb"/><circle cx="12" cy="12" r="5" fill="#facc15"/></svg>"##;

/// Drawings of our own, one for each way of being drawn.
const SAMPLES: [&str; 6] = [
    r#"<svg viewBox="0 0 24 24"><path d="M3 12L12 3L21 12V21H3Z" fill="none" stroke="black" stroke-width="2" stroke-linejoin="round"/></svg>"#,
    r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M12 2a10 10 0 1 1 0 20a10 10 0 1 1 0-20ZM12 7a5 5 0 1 1 0 10a5 5 0 1 1 0-10Z"/></svg>"#,
    TWO,
    r##"<svg viewBox="0 0 24 24"><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient><path d="M12 2L22 22H2Z" fill="url(#g)"/></svg>"##,
    r#"<svg viewBox="0 0 24 24"><text x="3" y="20" font-family="Arial" font-size="22">Wh</text></svg>"#,
    "M4 4H20V8H14V20H10V8H4Z",
];

#[test]
fn an_import_is_stored_under_its_content() {
    let dir = Temp::new("own-import");
    let icons = dir.path().join("icons");
    let name = import_with(&helper(), &icons, TWO.as_bytes()).expect("import");
    assert!(file(&icons, &name).is_some_and(|p| p.is_file()), "{name}");
    assert_eq!(
        import_with(&helper(), &icons, TWO.as_bytes()),
        Ok(name.clone())
    );
    assert_eq!(app::list(&icons), std::slice::from_ref(&name));
    let icon = load(&icons, &name).expect("load");
    assert!(icon.own && icon.parts.len() == 2);
    // Only the finished file is left.
    assert_eq!(std::fs::read_dir(&icons).expect("folder").count(), 1);
}

#[test]
fn a_refusal_of_the_helper_is_passed_on() {
    let dir = Temp::new("own-refused");
    let refused = |bytes: &[u8]| import_with(&helper(), dir.path(), bytes).expect_err("refused");
    assert_eq!(refused(b"hello"), "This is not an SVG");
    assert_eq!(
        refused(b"https://example.com/a.svg"),
        "Paste the SVG itself or choose the file"
    );
    assert_eq!(refused(&vec![b' '; MAX_IN + 1]), TOO_LARGE);
    assert_eq!(std::fs::read_dir(dir.path()).expect("folder").count(), 0);
}

/// Every library icon and sample at 24, 32 and 64 px, on the wheel's disc colour.
#[test]
fn a_sheet_of_the_icons_is_drawn() {
    let dir = Temp::new("own-sheet");
    let mut painter = Painter::new().expect("painter");
    painter.own_dir = Some(dir.path().to_path_buf());
    let mut names: Vec<String> = SAMPLES
        .iter()
        .map(|svg| {
            let started = std::time::Instant::now();
            import_with(&helper(), dir.path(), svg.as_bytes()).unwrap_or_else(|e| {
                // About 5 s is the import's time limit, less is one of the converter's own.
                let ran = started.elapsed();
                let again = std::time::Instant::now();
                let mut child = std::process::Command::new(helper())
                    .arg("icon")
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("helper");
                std::io::Write::write_all(&mut child.stdin.take().expect("pipe"), svg.as_bytes())
                    .expect("write");
                let out = child.wait_with_output().expect("output");
                panic!(
                    "{e}: {svg}\nran {ran:?}; without a limit {:?} in {:?}: {}",
                    out.status,
                    again.elapsed(),
                    String::from_utf8_lossy(&out.stderr)
                )
            })
        })
        .collect();
    // A missing one gets the fallback, never an empty place.
    names.push("own:0000000000000000".to_owned());
    names.extend(
        whirl_core::library_names::LIBRARY
            .iter()
            .map(|(name, _)| format!("lib:{name}")),
    );
    const COLUMNS: usize = 8;
    const SIZES: [usize; 3] = [24, 32, 64];
    const CELL: usize = 8 + 24 + 8 + 32 + 8 + 64 + 16;
    const ROW: usize = 72;
    let width = COLUMNS * CELL;
    let height = names.len().div_ceil(COLUMNS) * ROW;
    let mut sheet = [0x1f, 0x1d, 0x1d, 0xff].repeat(width * height);
    for (at, name) in names.iter().enumerate() {
        let (mut x, y) = (at % COLUMNS * CELL + 8, at / COLUMNS * ROW + 4);
        for size in SIZES {
            let surface = painter
                .glyph(name, size as u32, rgb(0xf4f4f5))
                .expect("glyph");
            let mut drawn = 0;
            for (row, line) in surface.pixels().chunks_exact(size * 4).enumerate() {
                for (column, pixel) in line.as_chunks::<4>().0.iter().enumerate() {
                    drawn += u32::from(pixel[3] > 0);
                    let under = 255 - u16::from(pixel[3]);
                    let start = ((y + row) * width + x + column) * 4;
                    for (channel, &top) in sheet[start..start + 3].iter_mut().zip(pixel) {
                        *channel =
                            (u16::from(top) + u16::from(*channel) * under / 255).min(255) as u8;
                    }
                }
            }
            assert!(drawn > 0, "{name} at {size} draws nothing");
            x += size + 8;
        }
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/pictures");
    std::fs::create_dir_all(&out).expect("folder");
    write_png(
        &out.join("icon-sheet.png"),
        width as u32,
        height as u32,
        &sheet,
    );
}

fn write_png(path: &Path, width: u32, height: u32, pixels: &[u8]) {
    // SAFETY: plain COM calls on this test's thread; the buffer holds `height` rows of `width`.
    unsafe {
        // Already done on a reused thread, which is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC");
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

/// The fonts are read outside the drawing's time, and everything else inside it.
#[test]
fn the_drawing_limit_applies_from_the_helpers_mark() {
    let path = r#"<path d="M1 1C2 9 9 2 12 12S20 3 22 22L3 20Z"/>"#.repeat(8_000);
    let svg = format!(
        r#"<svg viewBox="0 0 24 24"><text y="20" font-family="No Such Font">Wh</text>{path}</svg>"#
    );
    // No time at all for the drawing: that it ends at once, long before the whole limit, shows
    // that the helper's mark starts the drawing limit.
    let (all, drawing) = (Duration::from_secs(60), Duration::ZERO);
    let started = std::time::Instant::now();
    assert!(converter::feed(&helper(), "icon", svg.into_bytes(), all, drawing).is_none());
    assert!(started.elapsed() < all);
    // With time enough for it, a small drawing with letters is made.
    let svg = r#"<svg viewBox="0 0 24 24"><text y="20">Wh</text><path d="M1 1h9v9z"/></svg>"#;
    let enough = Duration::from_secs(20);
    let made = converter::feed(&helper(), "icon", svg.into(), all, enough);
    assert!(made.is_some_and(|(out, _)| !out.is_empty()));
}
