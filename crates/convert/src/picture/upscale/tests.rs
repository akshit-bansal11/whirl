//! Everything that does not need the real engine: a script stands in for it.

use std::cell::{Cell, RefCell};
use std::fs;
use std::sync::atomic::AtomicBool;

use tempfile::TempDir;
use whirl_core::upscale::{NO_PICTURE, NO_VULKAN, TOO_LARGE, TOO_LARGE_2X};

use super::*;
use crate::LIMITS;

fn picture(path: &Path, w: u32, h: u32) {
    write_png(path, &Img::new(w, h, [10, 20, 30, 255])).expect("png");
}

#[cfg(windows)]
fn engine(path: &Path, script: &str) {
    fs::write(path, format!("@echo off\r\n{script}\r\n")).expect("engine");
}

#[cfg(unix)]
fn engine(path: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let text = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{script}\n");
    fs::write(path, text).expect("engine");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("engine");
    // Another test's new process may hold the file open for a moment, and it cannot be run then.
    while std::process::Command::new(path)
        .arg("--probe")
        .status()
        .is_err()
    {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A folder with a source, an output folder, and a script as the engine. It writes a copy of the
/// file beside it that has the name of the output, if there is one.
struct Bench {
    dir: TempDir,
}

impl Bench {
    #[cfg(windows)]
    const COPY: &str = "if exist \"%~dp0%~nx4\" copy /y \"%~dp0%~nx4\" \"%~4\" >nul\r\n\
                        echo 50.00%%>&2";
    #[cfg(unix)]
    const COPY: &str = "cp \"$(dirname \"$0\")/$(basename \"$4\")\" \"$4\" 2>/dev/null\n\
                        echo 50.00% >&2";

    fn new(script: &str) -> Bench {
        let dir = tempfile::tempdir().expect("folder");
        fs::create_dir(dir.path().join("out")).expect("out");
        engine(&dir.path().join("engine.cmd"), script);
        picture(&dir.path().join("photo.png"), 8, 8);
        Bench { dir }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// What the engine will write in the step `name`.
    fn will_write(&self, name: &str, side: u32) {
        picture(&self.at(name), side, side);
    }

    fn run(&self, amount: u32, cancel: bool) -> (Result<Vec<PathBuf>, String>, Vec<f32>) {
        let said = RefCell::new(Vec::new());
        let report = |f| said.borrow_mut().push(f);
        let out = self.at("out");
        let ctx = Ctx {
            out: &out,
            limits: LIMITS,
            cancel: &AtomicBool::new(cancel),
            report: &report,
            alive: &|| {},
            beaten: &Cell::new(None),
            note: &|_| {},
        };
        let result = upscale(
            &self.at("engine.cmd"),
            self.dir.path(),
            &self.at("photo.png"),
            amount,
            &MODELS[2],
            &ctx,
        )
        .map_err(|e| e.0);
        assert!(!out.join(".upscale").exists(), "the work folder stayed");
        (result, said.into_inner())
    }
}

fn size_of(path: &Path) -> (u32, u32) {
    let file = fs::read(path).expect("result");
    let (img, _) = system::decode(&file, false, MAX_PIXELS).expect("picture");
    (img.w, img.h)
}

#[test]
fn every_amount_ends_at_its_size() {
    for (amount, steps, side) in [
        (2, &[("0.png", 32)][..], 16),
        (4, &[("0.png", 32)][..], 32),
        (8, &[("0.png", 32), ("2.png", 64)][..], 64),
        (16, &[("0.png", 32), ("1.png", 128)][..], 128),
    ] {
        let bench = Bench::new(Bench::COPY);
        for &(name, side) in steps {
            bench.will_write(name, side);
        }
        let (result, said) = bench.run(amount, false);
        let out = result.expect("upscaled");
        assert_eq!(
            out,
            [bench.at("out").join(format!("photo ({amount}x).png"))]
        );
        assert_eq!(size_of(&out[0]), (side, side));
        assert_eq!(said.last(), Some(&1.0));
        assert!(said.is_sorted(), "{amount}x: {said:?}");
        // Never over an earlier one.
        let again = bench.run(amount, false).0.expect("again");
        assert_eq!(
            again,
            [bench.at("out").join(format!("photo ({amount}x) (2).png"))]
        );
    }
}

#[test]
fn an_engine_that_makes_nothing_or_the_wrong_size_is_a_failure() {
    let bench = Bench::new(if cfg!(windows) { "exit /b 0" } else { "exit 0" });
    assert_eq!(bench.run(4, false).0, Err(NO_PICTURE.to_owned()));
    let bench = Bench::new(Bench::COPY);
    bench.will_write("0.png", 31);
    assert_eq!(bench.run(4, false).0, Err(NO_PICTURE.to_owned()));
}

#[cfg(windows)]
#[test]
fn a_bad_end_of_the_engine_is_said_plainly() {
    let bench = Bench::new("echo invalid gpu device>&2\r\nexit /b -1");
    assert_eq!(bench.run(4, false).0, Err(NO_VULKAN.to_owned()));
    let bench = Bench::new("exit /b -1073740791");
    let said = bench.run(4, false).0.expect_err("broken model");
    assert!(said.contains("model is broken"), "{said}");
    let bench = Bench::new("exit /b -1073741819");
    let said = bench.run(4, false).0.expect_err("memory");
    assert!(said.contains("memory"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_bad_end_of_the_engine_is_said_plainly() {
    let bench = Bench::new("echo invalid gpu device >&2\nexit 255");
    assert_eq!(bench.run(4, false).0, Err(NO_VULKAN.to_owned()));
    let bench = Bench::new("exit 127");
    let said = bench.run(4, false).0.expect_err("no libraries");
    assert!(said.contains("libgomp.so.1"), "{said}");
}

#[test]
fn cancel_stops_the_run() {
    let bench = Bench::new(if cfg!(windows) {
        "ping -n 60 127.0.0.1 >nul"
    } else {
        "sleep 60"
    });
    let began = Instant::now();
    assert!(bench.run(4, true).0.is_err());
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[test]
fn the_entry_has_a_model_ring_only_for_several_models() {
    let none = entry(&[]);
    assert!(none.options.is_empty() && !none.choose && none.tool);
    let one = entry(&[&MODELS[2]]);
    let ids: Vec<_> = one.options.iter().map(|c| c.id.as_ref()).collect();
    assert_eq!(ids, ["2x:fast", "4x:fast", "8x:fast", "16x:fast"]);
    assert!(one.choose && one.options.iter().all(|c| c.options.is_empty()));
    let all: Vec<&Model> = MODELS.iter().collect();
    let several = entry(&all);
    let labels: Vec<_> = several.options[1]
        .options
        .iter()
        .map(|c| c.label.as_ref())
        .collect();
    assert_eq!(labels, ["Photo", "Drawings", "Fast", "Fidelity"]);
    assert_eq!(several.options[1].options[2].id, "4x:fast");
}

#[test]
fn the_middle_says_the_size_and_what_is_too_large_is_grey() {
    let mut offer = entry(&[&MODELS[2]]);
    annotate(&mut offer, Some((2000, 1500)), true);
    assert_eq!(offer.options[1].note.as_deref(), Some("8000 x 6000"));
    let off: Vec<_> = offer.options.iter().map(|c| c.off.as_deref()).collect();
    // 8x of 3 megapixels is 192, which still fits.
    assert_eq!(off, [None, None, None, Some(TOO_LARGE)]);
    let mut offer = entry(&[&MODELS[2]]);
    annotate(&mut offer, Some((6000, 4000)), true);
    assert_eq!(offer.options[0].off.as_deref(), Some(TOO_LARGE_2X));
    annotate(&mut offer, None, false);
    assert!(offer.options.iter().all(|c| c.off.is_some()));
}

#[test]
fn the_largest_file_counts_and_an_animation_takes_the_entry_away() {
    let dir = tempfile::tempdir().expect("folder");
    let at = |name: &str| dir.path().join(name);
    picture(&at("small.png"), 10, 10);
    picture(&at("large.png"), 40, 30);
    let mut offers = vec![entry(&[&MODELS[2]])];
    size_up(&mut offers, &[at("small.png"), at("large.png")]);
    assert_eq!(offers[0].options[0].note.as_deref(), Some("80 x 60"));

    let mut apng = b"\x89PNG\r\n\x1a\n".to_vec();
    apng.extend([0, 0, 0, 0]);
    apng.extend(b"acTL");
    apng.extend([0, 0, 0, 0]);
    apng.extend([0; 8]);
    assert!(animated(std::io::Cursor::new(&apng)));
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    webp.push(2);
    assert!(animated(std::io::Cursor::new(&webp)));
    assert!(!animated(fs::File::open(at("small.png")).expect("png")));
    fs::write(at("moving.png"), apng).expect("apng");
    size_up(&mut offers, &[at("moving.png")]);
    assert!(offers.is_empty());
}

#[test]
fn the_colour_profile_goes_in_and_the_pixels_stay() {
    let dir = tempfile::tempdir().expect("folder");
    let path = dir.path().join("a.png");
    picture(&path, 4, 4);
    let plain = fs::read(&path).expect("png");
    let profile = vec![7u8; 500];
    let with = with_profile(&plain, &profile).expect("profile");
    let mut reader = png::Decoder::new(std::io::Cursor::new(&with))
        .read_info()
        .expect("a whole PNG");
    assert_eq!(reader.info().icc_profile.as_deref(), Some(&profile[..]));
    let mut pixels = vec![0; reader.output_buffer_size().expect("size")];
    reader.next_frame(&mut pixels).expect("pixels");
    assert_eq!(pixels[..3], [10, 20, 30]);
    assert!(with_profile(&plain[..20], &profile).is_err());
}

#[test]
fn a_file_that_blocks_leaves_the_size_unknown_and_the_menu_on_time() {
    let files = [PathBuf::from("fine"), PathBuf::from("stuck")];
    let began = Instant::now();
    let size = largest(&files, Duration::from_millis(200), |path| {
        if path.ends_with("stuck") {
            std::thread::sleep(Duration::from_secs(60));
        }
        Probe::Size(10, 10)
    });
    assert_eq!(size, Some(None));
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[cfg(windows)]
#[test]
fn a_file_that_is_only_in_the_cloud_is_not_opened() {
    assert!(away(0x40_0000) && away(0x1000));
    // Read-only, archive, normal.
    assert!(!away(0x1) && !away(0x20) && !away(0x80));
}

#[test]
fn a_full_disk_is_said() {
    let dir = tempfile::tempdir().expect("folder");
    let said = |need| or_full(dir.path(), need, Error::new(NO_PICTURE)).0;
    assert_eq!(said(u64::MAX), FULL);
    assert_eq!(said(0), NO_PICTURE);
}
