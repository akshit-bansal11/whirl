//! Pictures: read, change, write.

mod anim;
pub(crate) mod icons;
pub(crate) mod img;
mod jxl;
mod media;
pub(crate) mod meta;
pub(crate) mod svg;
#[cfg_attr(windows, path = "wic.rs")]
pub(crate) mod system;
#[cfg(test)]
mod tests;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod upscale;

/// Upscaling is not on this system yet: it needs the download of the engine.
#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) mod upscale {
    use std::path::PathBuf;

    use crate::contract::not_here;
    use crate::{Ctx, Error, Job, Offer};

    pub(crate) fn size_up(_: &mut Vec<Offer>, _: &[PathBuf]) {}

    pub(super) fn run(_: &Job, _: &Ctx) -> Result<Vec<PathBuf>, Error> {
        Err(not_here())
    }
}

use std::path::{Path, PathBuf};

use crate::{Ctx, Error, Family, Input, Job, Kind, Offer, Setting, Settings};
use anim::Frame;
use img::Img;

const RAW: &[&str] = &[
    "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "pef", "srw",
];
const NATIVE: &[&str] = &[
    "jpg", "png", "apng", "webp", "gif", "bmp", "dib", "tiff", "ico", "cur", "icns", "heic",
    "heif", "avif", "jxl", "jxr", "wdp", "dds", "svg", "svgz",
];
/// Read through `whirl-media.exe`.
const RARE: &[&str] = &[
    "psd", "tga", "pcx", "ppm", "pgm", "pbm", "pnm", "qoi", "exr", "hdr", "dpx", "jp2", "j2k",
];
const TARGETS: &[(&str, &str)] = &[
    ("jpg", "JPG"),
    ("png", "PNG"),
    ("webp", "WEBP"),
    ("pdf", "PDF"),
    ("gif", "GIF"),
    ("bmp", "BMP"),
    ("tiff", "TIFF"),
    ("ico", "ICO"),
    ("icns", "ICNS"),
];

const SETTINGS: &[Setting] = &[
    Setting {
        key: "jpg.quality",
        group: "JPG",
        label: "Quality",
        input: Input::Number {
            min: 1,
            max: 100,
            default: 90,
        },
    },
    Setting {
        key: "webp.quality",
        group: "WEBP",
        label: "Quality (pictures with few colours are saved lossless)",
        input: Input::Number {
            min: 1,
            max: 100,
            default: 80,
        },
    },
    Setting {
        key: "picture.metadata",
        group: "Pictures",
        label: "Keep metadata",
        input: Input::Toggle { default: true },
    },
    Setting {
        key: "picture.background",
        group: "Pictures",
        label: "Background for transparency",
        input: Input::Choice {
            choices: &[("white", "White"), ("black", "Black")],
            default: "white",
        },
    },
    Setting {
        key: "picture.resize",
        group: "Pictures",
        label: "Resize",
        input: Input::Choice {
            choices: &[
                ("none", "No"),
                ("percent", "Percent"),
                ("long", "Long edge"),
                ("width", "Width"),
                ("height", "Height"),
            ],
            default: "none",
        },
    },
    Setting {
        key: "picture.amount",
        group: "Pictures",
        label: "Percent or pixels",
        input: Input::Number {
            min: 1,
            max: 32_000,
            default: 100,
        },
    },
    Setting {
        key: "picture.rotate",
        group: "Pictures",
        label: "Rotate",
        input: Input::Choice {
            choices: &[
                ("0", "No"),
                ("90", "Right"),
                ("180", "Half turn"),
                ("270", "Left"),
            ],
            default: "0",
        },
    },
    Setting {
        key: "picture.flip",
        group: "Pictures",
        label: "Flip",
        input: Input::Choice {
            choices: &[
                ("none", "No"),
                ("h", "Left to right"),
                ("v", "Top to bottom"),
            ],
            default: "none",
        },
    },
    Setting {
        key: "picture.grey",
        group: "Pictures",
        label: "Greyscale",
        input: Input::Toggle { default: false },
    },
    Setting {
        key: "tiff.compression",
        group: "TIFF",
        label: "Compression",
        input: Input::Choice {
            choices: &[("lzw", "LZW"), ("zip", "ZIP"), ("none", "None")],
            default: "lzw",
        },
    },
    Setting {
        key: "ico.sizes",
        group: "ICO",
        label: "Sizes (pixels, up to 256)",
        input: Input::Text {
            max: 60,
            default: "16,32,48,64,128,256",
        },
    },
];

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: SETTINGS,
};

fn has_media() -> bool {
    crate::contract::media_program().is_some()
}

pub(crate) fn readable(kind: &Kind) -> bool {
    ((kind.is_any(NATIVE) || kind.is_any(RAW)) && system::reads(kind.ext()))
        || (kind.is_any(RARE) && has_media())
}

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    if inputs.is_empty() || !inputs.iter().all(readable) {
        return Vec::new();
    }
    let mut all: Vec<Offer> = TARGETS
        .iter()
        .filter(|(id, _)| system::writes(id) && !inputs.iter().all(|k| k.ext() == *id))
        .map(|&(id, label)| {
            if id == "pdf" && count > 1 {
                let mut offer = Offer::format(id, label, icon(id));
                offer.join = true;
                let mut offer = offer.options(&[
                    ("one", "One PDF", "lib:files"),
                    ("separate", "Separate", "lib:copy"),
                ]);
                offer.options[1].join = false;
                offer.choose = true;
                offer
            } else {
                let offer = Offer::format(id, label, icon(id));
                if id == "webp" && has_media() {
                    offer.options(&[
                        ("lossy", "Lossy", "lib:feather"),
                        ("lossless", "Lossless", "lib:gem"),
                    ])
                } else {
                    offer
                }
            }
        })
        .collect();
    if has_media() {
        for (id, label) in [("jp2", "JP2"), ("tga", "TGA"), ("qoi", "QOI")] {
            all.push(Offer::format(id, label, icon(id)));
        }
    }
    // The most used edits first.
    all.push(Offer::tool("resize", "Resize", "lib:resize").options(&[
        ("half", "Half", "lib:shrink"),
        ("double", "Double", "lib:expand"),
        ("p25", "25%", "lib:minimize"),
        ("p75", "75%", "lib:maximize"),
        ("long1920", "1920 px", "lib:tv"),
        ("long1280", "1280 px", "lib:monitor"),
    ]));
    all.push(
        Offer::tool("compress", "Compress", "lib:compress").options(&[
            ("high", "High", "lib:signal-high"),
            ("medium", "Medium", "lib:signal-medium"),
            ("low", "Low", "lib:signal-low"),
            ("mb1", "Under 1 MB", "lib:hard-drive"),
            ("kb200", "Under 200 KB", "lib:feather"),
        ]),
    );
    all.extend([crate::turns::rotate(), crate::turns::flip()]);
    if count > 1 {
        let mut join = Offer::tool("join", "Join", "lib:combine");
        join.join = true;
        all.push(join.options(&[
            ("down", "Below", "lib:arrow-down"),
            ("right", "Side by side", "lib:arrow-right"),
            ("long", "Long picture", "lib:gallery-vertical"),
        ]));
    }
    #[cfg(any(windows, target_os = "linux"))]
    all.push(upscale::offer());
    all.push(Offer::tool("clean", "Remove info", "lib:eraser"));
    all.push(Offer::tool("trim", "Trim edges", "lib:crop"));
    all.push(Offer::tool("grey", "Greyscale", "lib:greyscale"));
    // What holds one picture says which one it takes from an animation.
    if inputs.iter().any(|k| k.is_any(&["gif", "jxl"])) {
        for offer in &mut all {
            if offer.id == "pdf" {
                for choice in &mut offer.options {
                    choice.label = if choice.join {
                        "One PDF, first frames".into()
                    } else {
                        "Separate, first frames".into()
                    };
                }
            }
            let one = STILL.contains(&offer.id) || offer.id == "pdf";
            if one && offer.options.is_empty() {
                let still = std::mem::replace(offer, Offer::format("", "", "lib:image"));
                *offer = still.options(&[("first", "First frame", "lib:camera")]);
            }
        }
    }
    all
}

/// The icon of one format.
fn icon(id: &str) -> &'static str {
    match id {
        "jpg" => "lib:file-image",
        "webp" => "lib:globe",
        "pdf" => "lib:docs",
        "gif" => "lib:image-play",
        "bmp" => "lib:grid-2x2",
        "tiff" => "lib:layers",
        "ico" => "lib:app-window",
        "icns" => "lib:apple",
        "jp2" => "lib:aperture",
        "tga" => "lib:gamepad",
        "qoi" => "lib:bolt",
        _ => "lib:image",
    }
}

/// A decoded input. Still pictures have one frame.
pub(crate) struct Picture {
    pub frames: Vec<Frame>,
    pub icc: Vec<u8>,
    /// The frames are pages of a document, not an animation.
    pub pages: bool,
}

impl Picture {
    fn still(img: Img, icc: Vec<u8>) -> Self {
        Self {
            frames: vec![Frame { img, delay_ms: 0 }],
            icc,
            pages: false,
        }
    }

    fn map(&mut self, change: impl Fn(&Img) -> Img) {
        for frame in &mut self.frames {
            frame.img = change(&frame.img);
        }
    }
}

/// What a person has to install when Windows cannot open this kind.
fn codec_hint(kind: &Kind) -> Option<&'static str> {
    // Elsewhere there is nothing a person could install.
    if cfg!(not(windows)) {
        return None;
    }
    match kind.ext() {
        "heic" | "heif" => Some(
            "Windows needs the HEIF Image Extensions and HEVC Video Extensions codecs from the \
             Microsoft Store to open this picture",
        ),
        "avif" => Some(
            "Windows needs the AV1 Video Extension codec from the Microsoft Store to open this \
             picture",
        ),
        e if RAW.contains(&e) => Some(
            "Windows needs the Raw Image Extension codec from the Microsoft Store to open this \
             picture",
        ),
        _ => None,
    }
}

pub(crate) fn decode(source: &Path, ctx: &Ctx) -> Result<Picture, Error> {
    let kind = Kind::of(source);
    let file = ctx.read(source)?;
    let max = ctx.limits.pixels;
    if kind.is_any(&["svg", "svgz"]) {
        let (img, left_out) = svg::draw(&file, 1024, max, ctx.limits.unpacked)?;
        if left_out {
            ctx.note("Pictures inside the SVG were left out");
        }
        return Ok(Picture::still(img, Vec::new()));
    }
    if kind.ext() == "jxl" {
        let (frames, icc) = jxl::decode(&file, max)?;
        return Ok(Picture {
            frames,
            icc,
            pages: false,
        });
    }
    if kind.is_any(RARE) {
        let (img, icc) = system::decode(&media::to_png(source, ctx)?, false, max)?;
        return Ok(Picture::still(img, icc));
    }
    if file.starts_with(b"GIF8") {
        return Ok(Picture {
            frames: anim::read_gif(&file, max)?,
            icc: Vec::new(),
            pages: false,
        });
    }
    if file.starts_with(b"\x89PNG")
        && let Some(frames) = anim::read_apng(&file, max)?
    {
        return Ok(Picture {
            frames,
            icc: Vec::new(),
            pages: false,
        });
    }
    if file.starts_with(b"icns") {
        let png = icons::icns_largest_png(&file)
            .ok_or_else(|| Error::new("This icon file has no picture that can be read"))?;
        let (img, icc) = system::decode(png, false, max)?;
        return Ok(Picture::still(img, icc));
    }
    if kind.ext() == "webp"
        && let Some(picture) = animated_webp(&file, max)?
    {
        return Ok(picture);
    }
    if kind.is_any(&["tiff", "heic", "heif", "avif"]) {
        let hint = |e| codec_hint(&kind).map_or(e, Error::new);
        let mut all = system::pages(&file, max).map_err(hint)?.into_iter();
        let (img, icc) = all
            .next()
            .ok_or_else(|| Error::new("This picture is damaged"))?;
        let mut picture = Picture::still(img, icc);
        picture
            .frames
            .extend(all.map(|(img, _)| Frame { img, delay_ms: 0 }));
        picture.pages = picture.frames.len() > 1;
        return Ok(picture);
    }
    #[cfg(target_os = "macos")]
    if kind.is_any(RAW) {
        let (img, icc) = system::raw(&file, kind.ext(), max)?;
        return Ok(Picture::still(img, icc));
    }
    let mut file = file;
    if kind.ext() == "cur" {
        icons::cursor_as_icon(&mut file);
    }
    match system::decode(&file, kind.is_any(&["ico", "cur"]), max) {
        Ok((img, icc)) => Ok(Picture::still(img, icc)),
        // Windows without the WEBP extension.
        Err(error) if kind.ext() == "webp" => read_webp(&file, max).ok_or(error),
        // Windows reads only the block-compressed kinds of DDS.
        Err(_) if kind.ext() == "dds" && has_media() => {
            let (img, icc) = system::decode(&media::to_png(source, ctx)?, false, max)?;
            Ok(Picture::still(img, icc))
        }
        Err(error) => Err(codec_hint(&kind).map_or(error, Error::new)),
    }
}

/// All frames of an animated WEBP; `None` for a still one.
fn animated_webp(file: &[u8], max_pixels: u64) -> Result<Option<Picture>, Error> {
    let broken = |_| Error::new("This picture is damaged");
    let Ok(mut decoder) = image_webp::WebPDecoder::new(std::io::Cursor::new(file)) else {
        return Ok(None);
    };
    if !decoder.is_animated() {
        return Ok(None);
    }
    let (w, h) = decoder.dimensions();
    let count = decoder.num_frames();
    let pixels = u64::from(w) * u64::from(h);
    if pixels > max_pixels || pixels * 4 * (u64::from(count) + 1) > 1 << 30 {
        return Err(Error::new("The picture is too large"));
    }
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| Error::new("The picture is too large"))?;
    let mut data = vec![0; size];
    let mut frames = Vec::new();
    for _ in 0..count {
        let delay_ms = decoder.read_frame(&mut data).map_err(broken)?;
        let px = if decoder.has_alpha() {
            data.clone()
        } else {
            data.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect()
        };
        frames.push(Frame {
            img: Img { w, h, px },
            delay_ms,
        });
    }
    if frames.is_empty() {
        return Err(Error::new("This picture is damaged"));
    }
    Ok(Some(Picture {
        frames,
        icc: decoder.icc_profile().ok().flatten().unwrap_or_default(),
        pages: false,
    }))
}

/// For a result that holds one picture: GIF and JXL give their first frame, as the option says;
/// other animations are refused rather than cut down without a word.
pub(crate) fn first_frame_only(picture: &mut Picture, kind: &Kind) -> Result<(), Error> {
    if picture.frames.len() > 1 && !kind.is_any(&["gif", "jxl"]) {
        return Err(Error::new(
            "This animation has several frames. Only GIF, PNG and WEBP can hold them",
        ));
    }
    picture.frames.truncate(1);
    Ok(())
}

/// Formats that hold one picture.
const STILL: &[&str] = &["jpg", "bmp", "tiff", "ico", "icns", "jp2", "tga", "qoi"];

/// The pixels of a still WEBP, for an icon on a Windows without the extension.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn read_webp_still(file: &[u8], max_pixels: u64) -> Option<Img> {
    read_webp(file, max_pixels)?
        .frames
        .into_iter()
        .next()
        .map(|f| f.img)
}

fn read_webp(file: &[u8], max_pixels: u64) -> Option<Picture> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(file)).ok()?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > max_pixels {
        return None;
    }
    let mut data = vec![0; decoder.output_buffer_size()?];
    decoder.read_image(&mut data).ok()?;
    if !decoder.has_alpha() {
        data = data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();
    }
    let icc = decoder.icc_profile().ok().flatten().unwrap_or_default();
    Some(Picture::still(Img { w, h, px: data }, icc))
}

pub(crate) fn background(settings: &Settings) -> [u8; 3] {
    if settings.text("picture.background") == "black" {
        [0; 3]
    } else {
        [255; 3]
    }
}

fn scaled(img: &Img, mode: &str, amount: u64, max_pixels: u64) -> Result<Img, Error> {
    let (w, h) = (u64::from(img.w), u64::from(img.h));
    let ratio = |to: u64, of: u64| ((w * to + of / 2) / of, (h * to + of / 2) / of);
    let (nw, nh) = match mode {
        "percent" => ratio(amount, 100),
        "long" => ratio(amount, w.max(h)),
        "width" => ratio(amount, w),
        "height" => ratio(amount, h),
        _ => (w, h),
    };
    let (nw, nh) = (nw.max(1), nh.max(1));
    if nw.saturating_mul(nh) > max_pixels {
        return Err(Error::new("The result would be too large"));
    }
    Ok(img.resize(nw as u32, nh as u32))
}

/// The size, rotation, flip and grey of the Settings tab.
pub(crate) fn apply_settings(
    picture: &mut Picture,
    settings: &Settings,
    max: u64,
) -> Result<(), Error> {
    let mode = settings.text("picture.resize");
    let amount = settings.number("picture.amount").unsigned_abs();
    let quarters = match settings.text("picture.rotate") {
        "90" => 1,
        "180" => 2,
        "270" => 3,
        _ => 0,
    };
    for frame in &mut picture.frames {
        let mut img = scaled(&frame.img, mode, amount, max)?.rotate(quarters);
        match settings.text("picture.flip") {
            "h" => img = img.flip_horizontal(),
            "v" => img = img.flip_vertical(),
            _ => {}
        }
        if settings.toggle("picture.grey") {
            img.greyscale();
        }
        frame.img = img;
    }
    Ok(())
}

/// Where a result of a tool goes: the format of the source if it can be written.
fn same_format(kind: &Kind) -> &str {
    match kind.ext() {
        "jpg" | "png" | "gif" | "bmp" | "tiff" | "webp" | "ico" | "icns" => kind.ext(),
        "heic" | "heif" | "avif" => "jpg",
        e if RAW.contains(&e) => "jpg",
        _ => "png",
    }
}

fn ico_sizes(text: &str) -> Vec<u32> {
    let mut sizes: Vec<u32> = text
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .filter(|s| (1..=256).contains(s))
        .take(16)
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty() {
        sizes = icons::ICO_SIZES.to_vec();
    }
    sizes
}

/// The picture fitted into a clear square.
fn square(img: &Img, side: u32) -> Img {
    let long = img.w.max(img.h);
    let fit =
        |v: u32| ((u64::from(v) * u64::from(side) + u64::from(long) / 2) / u64::from(long)) as u32;
    let small = img.resize(fit(img.w), fit(img.h));
    let mut out = Img::new(side, side, [0; 4]);
    for y in 0..small.h {
        for x in 0..small.w {
            out.put(
                (side - small.w) / 2 + x,
                (side - small.h) / 2 + y,
                small.get(x, y),
            );
        }
    }
    out
}

struct Write<'a> {
    ctx: &'a Ctx<'a>,
    /// For WEBP: lossless or not, by the colours of the picture when not chosen.
    lossless: Option<bool>,
    format: &'a str,
    quality: u8,
    settings: &'a Settings<'a>,
    /// The source file, when its metadata is to be kept.
    metadata: Option<&'a [u8]>,
}

/// A PNG for an icon. It has to have 32 bits a pixel, also when nothing is clear: Windows does
/// not open an icon otherwise.
fn icon_png(img: &Img) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::new("The icon could not be written");
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, img.w, img.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&img.px).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

fn png_of(img: &Img, icc: &[u8]) -> Result<Vec<u8>, Error> {
    system::encode(
        img,
        &system::Options {
            format: system::Format::Png,
            quality: 100,
            tiff: 0,
            dpi: 0.0,
            icc,
            metadata: None,
        },
    )
}

fn encode(picture: &Picture, write: &Write) -> Result<Vec<u8>, Error> {
    let first = &picture.frames[0].img;
    let format = match write.format {
        "jpg" => system::Format::Jpg,
        "bmp" => system::Format::Bmp,
        "tiff" => system::Format::Tiff,
        "png" if picture.frames.len() > 1 => return anim::write_apng(&picture.frames),
        "png" => system::Format::Png,
        "gif" => return anim::write_gif(&picture.frames),
        "webp" => return webp(picture, write),
        "ico" => {
            let entries = ico_sizes(write.settings.text("ico.sizes"))
                .into_iter()
                .map(|s| Ok((s, icon_png(&square(first, s))?)))
                .collect::<Result<Vec<_>, Error>>()?;
            return Ok(icons::ico(&entries));
        }
        "icns" => {
            let long = first.w.max(first.h);
            let entries = icons::ICNS_TYPES
                .iter()
                // No size is made up by enlarging, except that the smallest is always there.
                .filter(|(_, s)| *s <= long.max(16))
                .map(|&(kind, s)| Ok((kind, icon_png(&square(first, s))?)))
                .collect::<Result<Vec<_>, Error>>()?;
            return Ok(icons::icns(&entries));
        }
        _ => return Err(Error::new("This format cannot be written")),
    };
    let mut img = first.clone();
    if format == system::Format::Jpg {
        img.flatten(background(write.settings));
    }
    system::encode(
        &img,
        &system::Options {
            format,
            quality: write.quality,
            tiff: match write.settings.text("tiff.compression") {
                "none" => 1,
                "zip" => 6,
                _ => 4,
            },
            dpi: 0.0,
            icc: &picture.icc,
            metadata: write.metadata,
        },
    )
}

fn few_colours(img: &Img) -> bool {
    let mut seen = std::collections::HashSet::new();
    img.px.as_chunks::<4>().0.iter().all(|p| {
        seen.insert(*p);
        seen.len() <= 256
    })
}

fn webp(picture: &Picture, write: &Write) -> Result<Vec<u8>, Error> {
    let first = &picture.frames[0].img;
    if first.w > 16_383 || first.h > 16_383 {
        return Err(Error::new("The picture is too large for WEBP"));
    }
    let lossless = write
        .lossless
        .unwrap_or_else(|| picture.frames.iter().all(|f| few_colours(&f.img)));
    if has_media() {
        let quality = i64::from(write.settings.number("webp.quality") as u8);
        return media::webp(write.ctx, picture, lossless, quality);
    }
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    if !picture.icc.is_empty() {
        encoder.set_icc_profile(picture.icc.clone());
    }
    encoder
        .encode(&first.px, first.w, first.h, image_webp::ColorType::Rgba8)
        .map_err(|_| Error::new("The picture could not be written as WEBP"))?;
    Ok(out)
}

fn save(ctx: &Ctx, source: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    let path = ctx.output(source, ext);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// Compresses at a level, or until the file is within a size.
fn compress(
    ctx: &Ctx,
    mut picture: Picture,
    source_format: &str,
    option: &str,
    settings: &Settings,
) -> Result<(String, Vec<u8>), Error> {
    let (mut quality, limit) = match option {
        "high" => (85, usize::MAX),
        "low" => (50, usize::MAX),
        "mb1" => (90, 1_000_000),
        "kb200" => (90, 200_000),
        _ => (70, usize::MAX),
    };
    // Only JPG trades quality for size here; a picture with clear parts stays PNG and shrinks.
    let clear = picture.frames.iter().any(|f| !f.img.opaque());
    let format = match source_format {
        "gif" => "gif",
        _ if clear || !system::writes("jpg") => "png",
        _ => "jpg",
    };
    for _ in 0..40 {
        let bytes = encode(
            &picture,
            &Write {
                ctx,
                lossless: None,
                format,
                quality,
                settings,
                metadata: None,
            },
        )?;
        if bytes.len() <= limit {
            return Ok((format.to_owned(), bytes));
        }
        if format == "jpg" && quality > 40 {
            quality -= 10;
        } else {
            picture.map(|i| i.resize(i.w * 4 / 5, i.h * 4 / 5));
        }
    }
    Err(Error::new("The picture cannot be made that small"))
}

fn join(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let option = job.option.unwrap_or("down");
    let down = option != "right";
    let mut parts = Vec::new();
    let mut total = 0u64;
    for (i, source) in job.inputs.iter().enumerate() {
        if ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        let mut picture = decode(source, ctx)?;
        if picture.frames.len() > 1 {
            return Err(Error::new(
                "Pictures with several pages or frames cannot be joined",
            ));
        }
        let img = picture.frames.swap_remove(0).img;
        total += u64::from(img.w) * u64::from(img.h);
        if total > ctx.limits.pixels {
            return Err(Error::new("The result would be too large"));
        }
        parts.push(img);
        ctx.progress((i + 1) as f32 / (job.inputs.len() + 1) as f32);
    }
    // A long picture has one width: the narrowest, so nothing is enlarged.
    if option == "long" {
        let width = parts.iter().map(|p| p.w).min().unwrap_or(1);
        for part in &mut parts {
            *part = scaled(part, "width", u64::from(width), ctx.limits.pixels)?;
        }
    }
    let [r, g, b] = background(&job.settings);
    let joined = img::join(&parts, down, [r, g, b, 255], ctx.limits.pixels)
        .ok_or_else(|| Error::new("The result would be too large"))?;
    let format = match same_format(&Kind::of(&job.inputs[0])) {
        "jpg" => "jpg",
        _ => "png",
    };
    let bytes = encode(
        &Picture::still(joined, Vec::new()),
        &Write {
            ctx,
            lossless: match option {
                "lossless" => Some(true),
                "lossy" => Some(false),
                _ => None,
            },
            format,
            quality: job.settings.number("jpg.quality") as u8,
            settings: &job.settings,
            metadata: None,
        },
    )?;
    Ok(vec![save(ctx, &job.inputs[0], format, &bytes)?])
}

/// One numbered file for each page.
fn every_page(job: &Job, ctx: &Ctx, picture: Picture) -> Result<Vec<PathBuf>, Error> {
    let source = &job.inputs[0];
    let count = picture.frames.len();
    let mut outputs = Vec::new();
    for (i, frame) in picture.frames.into_iter().enumerate() {
        if ctx.cancelled() {
            return Err(Error::new("Conversion cancelled"));
        }
        let mut page = Picture::still(frame.img, picture.icc.clone());
        apply_settings(&mut page, &job.settings, ctx.limits.pixels)?;
        let bytes = if matches!(job.to, "jp2" | "tga" | "qoi") {
            media::from_png(ctx, &png_of(&page.frames[0].img, &[])?, job.to)?
        } else {
            encode(
                &page,
                &Write {
                    ctx,
                    lossless: None,
                    format: job.to,
                    quality: job.settings.number("jpg.quality") as u8,
                    settings: &job.settings,
                    metadata: None,
                },
            )?
        };
        outputs.push(save(ctx, source, job.to, &bytes)?);
        ctx.progress((i + 1) as f32 / count as f32);
    }
    Ok(outputs)
}

pub fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    if job.to == "pdf" {
        return crate::pdf::from_pictures(job, ctx);
    }
    if job.to == whirl_core::upscale::OFFER {
        return upscale::run(job, ctx);
    }
    if job.to == "join" {
        return join(job, ctx);
    }
    let source = &job.inputs[0];
    let kind = Kind::of(source);
    let option = job.option.unwrap_or_default();
    if job.to == "clean" {
        let file = ctx.read(source)?;
        let stripped = match kind.ext() {
            "jpg" => meta::strip_jpeg(&file),
            "png" | "apng" => meta::strip_png(&file),
            "webp" => meta::strip_webp(&file),
            _ => None,
        };
        if let Some(bytes) = stripped {
            return Ok(vec![save(ctx, source, kind.ext(), &bytes)?]);
        }
    }
    let mut picture = decode(source, ctx)?;
    ctx.progress(0.5);
    let is_format = TARGETS.iter().any(|(id, _)| *id == job.to) || STILL.contains(&job.to);
    if picture.pages {
        if !is_format {
            return Err(Error::new(
                "This picture has several pages. Convert it to pictures first",
            ));
        }
        return every_page(job, ctx, picture);
    }
    if picture.frames.len() > 1 {
        // A tool that cannot keep the frames says so.
        let loses = job.to == "trim" || (job.to == "compress" && kind.ext() != "gif");
        if loses {
            return Err(Error::new(
                "This tool cannot keep the frames of an animation",
            ));
        }
        if STILL.contains(&job.to) {
            first_frame_only(&mut picture, &kind)?;
        }
    }
    let max = ctx.limits.pixels;
    let format = match job.to {
        "resize" => {
            let (mode, amount) = match option {
                "double" => ("percent", 200),
                "p25" => ("percent", 25),
                "p75" => ("percent", 75),
                "long1920" => ("long", 1920),
                "long1280" => ("long", 1280),
                _ => ("percent", 50),
            };
            for frame in &mut picture.frames {
                frame.img = scaled(&frame.img, mode, amount, max)?;
            }
            same_format(&kind)
        }
        "rotate" => {
            picture.map(|i| match option {
                "l90" => i.rotate(3),
                "r90" => i.rotate(1),
                _ => i.rotate(2),
            });
            same_format(&kind)
        }
        "flip" => {
            picture.map(|i| match option {
                "v" => i.flip_vertical(),
                _ => i.flip_horizontal(),
            });
            same_format(&kind)
        }
        "grey" => {
            for frame in &mut picture.frames {
                frame.img.greyscale();
            }
            same_format(&kind)
        }
        "trim" => {
            // All frames of an animation keep one size, so only a still picture is trimmed.
            if picture.frames.len() == 1 {
                picture.map(Img::trim);
            }
            same_format(&kind)
        }
        "clean" => same_format(&kind),
        "compress" => {
            let (ext, bytes) = compress(ctx, picture, same_format(&kind), option, &job.settings)?;
            return Ok(vec![save(ctx, source, &ext, &bytes)?]);
        }
        target => {
            apply_settings(&mut picture, &job.settings, max)?;
            if matches!(target, "jp2" | "tga" | "qoi") {
                let bytes = media::from_png(ctx, &png_of(&picture.frames[0].img, &[])?, target)?;
                return Ok(vec![save(ctx, source, target, &bytes)?]);
            }
            target
        }
    };
    let keep = job.to != "clean" && job.settings.toggle("picture.metadata");
    let original = if keep { Some(ctx.read(source)?) } else { None };
    let bytes = encode(
        &picture,
        &Write {
            ctx,
            lossless: match option {
                "lossless" => Some(true),
                "lossy" => Some(false),
                _ => None,
            },
            format,
            quality: job.settings.number("jpg.quality") as u8,
            settings: &job.settings,
            metadata: original.as_deref(),
        },
    )?;
    Ok(vec![save(ctx, source, format, &bytes)?])
}
