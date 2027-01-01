//! Upscaling as pure code: the models, the amounts, the limits, the passes of the engine, its
//! command line and what it says. `whirl-convert.exe` runs it.

use std::ffi::OsString;
use std::path::Path;

/// The engine's program, in the add-ons folder.
pub const ENGINE: &str = if cfg!(windows) {
    "realesrgan-ncnn-vulkan.exe"
} else {
    "realesrgan-ncnn-vulkan"
};
/// What the menu and the run call the offer.
pub const OFFER: &str = "upscale";

pub struct Model {
    /// The first part of the option is the amount, the second this.
    pub key: &'static str,
    /// The add-on that holds it.
    pub addon: &'static str,
    /// The name of its two files, without the ending.
    pub file: &'static str,
    /// Its name in the wheel.
    pub label: &'static str,
}

const fn model(
    key: &'static str,
    addon: &'static str,
    file: &'static str,
    label: &'static str,
) -> Model {
    Model {
        key,
        addon,
        file,
        label,
    }
}

pub const MODELS: &[Model] = &[
    model("photo", "upscale-photo", "realesrgan-x4plus", "Photo"),
    model(
        "drawings",
        "upscale-photo",
        "realesrgan-x4plus-anime",
        "Drawings",
    ),
    model("fast", "upscale-fast", "RealESRGAN_General_x4_v3", "Fast"),
    model("fidelity", "upscale-hifi", "4xHFA2k", "Fidelity"),
];

pub const AMOUNTS: [u32; 4] = [2, 4, 8, 16];
/// The most pixels of a result, and of anything the engine writes on the way: 16384 x 16384.
pub const MAX_PIXELS: u64 = 1 << 28;
pub const MAX_SIDE: u64 = 65_535;
/// Above this many pixels of a pass's result the engine works in small tiles, to save memory.
const SMALL_TILES: u64 = 150_000_000;

pub const TOO_LARGE: &str = "Too large: at most 268 MP";
/// 2x goes through a pass of 4x, so it takes a quarter of that.
pub const TOO_LARGE_2X: &str = "Too large: at most 16 MP in";
pub const NO_VULKAN: &str = "Needs a graphics card with Vulkan.";
const MODEL_BROKEN: &str = "The upscaling model is broken or missing. Remove it on the Add-ons \
                            page and download it again.";
const NO_MEMORY: &str = "Not enough memory to upscale this picture. Try a smaller amount.";
pub const NO_PICTURE: &str = "The upscaling engine made no picture.";
const FAILED: &str = "The upscaling engine stopped with an error.";
const NO_LIBRARIES: &str = "The upscaling engine needs libvulkan.so.1 and libgomp.so.1. Install them \
                            with your system's package manager.";

/// The amount and the model of an option such as `4x:fast`.
pub fn option(option: &str) -> Option<(u32, &'static Model)> {
    let (amount, key) = option.split_once("x:")?;
    let amount = amount.parse().ok().filter(|a| AMOUNTS.contains(a))?;
    Some((amount, MODELS.iter().find(|m| m.key == key)?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The engine, which makes 4x.
    Pass,
    /// Whirl's own scaler, to half.
    Half,
}

pub fn steps(amount: u32) -> &'static [Step] {
    use Step::{Half, Pass};
    match amount {
        2 => &[Pass, Half],
        4 => &[Pass],
        8 => &[Pass, Half, Pass],
        _ => &[Pass, Pass],
    }
}

/// The size of what each pass of `steps` writes.
pub fn passes(w: u32, h: u32, amount: u32) -> Vec<(u64, u64)> {
    let (mut w, mut h) = (u64::from(w), u64::from(h));
    let mut out = Vec::new();
    for step in steps(amount) {
        match step {
            Step::Pass => {
                (w, h) = (w * 4, h * 4);
                out.push((w, h));
            }
            Step::Half => (w, h) = (w / 2, h / 2),
        }
    }
    out
}

fn fits((w, h): (u64, u64)) -> bool {
    w <= MAX_SIDE && h <= MAX_SIDE && w.saturating_mul(h) <= MAX_PIXELS
}

/// Why a picture of this size cannot be made this many times as large.
pub fn check(w: u32, h: u32, amount: u32) -> Result<(), &'static str> {
    let result = (
        u64::from(w) * u64::from(amount),
        u64::from(h) * u64::from(amount),
    );
    if !fits(result) {
        return Err(TOO_LARGE);
    }
    if !passes(w, h, amount).into_iter().all(fits) {
        return Err(TOO_LARGE_2X);
    }
    Ok(())
}

/// How far all passes are, from 0 to 1, when pass `at` is `percent` done. A pass counts as much
/// as the pixels it reads.
pub fn overall(passes: &[(u64, u64)], at: usize, percent: f32) -> f32 {
    let weight = |&(w, h): &(u64, u64)| (w * h) as f64;
    let all: f64 = passes.iter().map(weight).sum();
    let before: f64 = passes.iter().take(at).map(weight).sum();
    let now = passes.get(at).map_or(0.0, weight);
    let part = f64::from(percent.clamp(0.0, 100.0)) / 100.0;
    ((before + now * part) / all.max(1.0)) as f32
}

/// The percent of a line such as `12.50%`.
pub fn percent(line: &str) -> Option<f32> {
    let number = line.trim().strip_suffix('%')?;
    number.parse().ok().filter(|n| (0.0..=100.0).contains(n))
}

/// The arguments of one pass. All paths are full ones.
pub fn args(
    dir: &Path,
    input: &Path,
    out: &Path,
    model: &Model,
    size: (u64, u64),
) -> Vec<OsString> {
    // The engine takes a model folder only when its path holds "models". Windows resolves the
    // ".." by the text alone, so no such folder is needed.
    let models = dir.join("models").join("..");
    let mut args: Vec<OsString> = vec![
        "-i".into(),
        input.into(),
        "-o".into(),
        out.into(),
        "-n".into(),
        model.file.into(),
        "-s".into(),
        "4".into(),
        "-m".into(),
        models.into(),
        "-f".into(),
        "png".into(),
    ];
    if size.0 * size.1 > SMALL_TILES {
        args.extend(["-t".into(), "100".into()]);
    }
    args
}

/// The sentence for an engine that ended badly. `no_gpu` when it said "invalid gpu device".
pub fn why(code: Option<i32>, no_gpu: bool) -> &'static str {
    match code.map(|c| c as u32) {
        _ if no_gpu => NO_VULKAN,
        // What a loader of Unix ends with when a library is not there.
        Some(127) if cfg!(unix) => NO_LIBRARIES,
        // STATUS_DLL_NOT_FOUND: there is no vulkan-1.dll.
        Some(0xC000_0135) => NO_VULKAN,
        // STATUS_STACK_BUFFER_OVERRUN, which is how it aborts on a model it cannot load.
        Some(0xC000_0409) => MODEL_BROKEN,
        // STATUS_ACCESS_VIOLATION: a refused allocation it did not check.
        Some(0xC000_0005) => NO_MEMORY,
        _ => FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_name_an_amount_and_a_model() {
        let (amount, model) = option("16x:fidelity").expect("option");
        assert_eq!((amount, model.addon), (16, "upscale-hifi"));
        for bad in ["3x:photo", "4x:none", "4x", "photo", "x:photo"] {
            assert!(option(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn every_amount_has_its_passes() {
        assert_eq!(passes(100, 50, 2), [(400, 200)]);
        assert_eq!(passes(100, 50, 4), [(400, 200)]);
        assert_eq!(passes(100, 50, 8), [(400, 200), (800, 400)]);
        assert_eq!(passes(100, 50, 16), [(400, 200), (1600, 800)]);
    }

    #[test]
    fn the_result_is_at_most_268_megapixels() {
        assert_eq!(check(1024, 1024, 16), Ok(()));
        assert_eq!(check(1025, 1024, 16), Err(TOO_LARGE));
        assert_eq!(check(4096, 4096, 4), Ok(()));
        assert_eq!(check(4096, 4096, 2), Ok(()));
        // The result of 2x would fit, the pass on the way to it does not.
        assert_eq!(check(6000, 4000, 2), Err(TOO_LARGE_2X));
        assert_eq!(check(32_768, 1, 2), Err(TOO_LARGE));
        assert_eq!(check(4096, 1, 16), Err(TOO_LARGE));
        assert_eq!(check(u32::MAX, u32::MAX, 16), Err(TOO_LARGE));
    }

    #[test]
    fn progress_is_one_number_over_all_passes() {
        let two = passes(10, 10, 16);
        assert_eq!(overall(&two, 0, 0.0), 0.0);
        assert!((overall(&two, 0, 100.0) - overall(&two, 1, 0.0)).abs() < 1e-6);
        assert!((overall(&two, 0, 100.0) - 1.0 / 17.0).abs() < 1e-6);
        assert_eq!(overall(&two, 1, 100.0), 1.0);
        assert_eq!(percent(" 12.50%"), Some(12.5));
        assert_eq!(percent("[0 llvmpipe]  queueC=0[1]"), None);
        assert_eq!(percent("250.00%"), None);
    }

    #[test]
    fn the_command_line_is_the_one_tried() {
        let model = &MODELS[2];
        let list = |size| args(Path::new("d"), Path::new("i"), Path::new("o"), model, size);
        let models = Path::new("d").join("models").join("..");
        let small = list((100, 100));
        assert_eq!(
            small,
            ["-i", "i", "-o", "o", "-n", model.file, "-s", "4", "-m"]
                .map(OsString::from)
                .into_iter()
                .chain([models.into(), "-f".into(), "png".into()])
                .collect::<Vec<_>>()
        );
        assert_eq!(list((16_384, 16_384)).last(), Some(&"100".into()));
    }

    #[test]
    fn a_bad_end_has_a_plain_sentence() {
        assert_eq!(why(Some(-1), true), NO_VULKAN);
        assert_eq!(why(Some(-1_073_741_515), false), NO_VULKAN);
        assert_eq!(why(Some(-1_073_740_791), false), MODEL_BROKEN);
        assert_eq!(why(Some(-1_073_741_819), false), NO_MEMORY);
        assert_eq!(why(Some(-1), false), FAILED);
        assert_eq!(why(None, false), FAILED);
    }

    // The list of this system's kind; a processor without an engine has none.
    #[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
    #[test]
    fn every_model_is_in_the_list_of_add_ons() {
        let list = if cfg!(windows) {
            crate::addons::ADDONS
        } else if cfg!(target_os = "macos") {
            crate::addons::MAC
        } else {
            crate::addons::LINUX
        };
        for model in MODELS {
            let addon = crate::addons::find(list, model.addon).expect("listed");
            let names = addon.names();
            for end in ["bin", "param"] {
                assert!(names.contains(&format!("{}.{end}", model.file).as_str()));
            }
            let engine = addon.needs.expect("an engine");
            let engine = crate::addons::find(list, engine).expect("listed");
            assert!(engine.names().contains(&ENGINE));
        }
    }
}
