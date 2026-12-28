//! Pictures: read, change, write.

mod anim;
pub(crate) mod icons;
pub(crate) mod img;
pub(crate) mod meta;
mod svg;
#[cfg(test)]
mod tests;
pub(crate) mod wic;

use std::path::{Path, PathBuf};

use crate::{Ctx, Error, Family, Input, Job, Kind, Offer, Setting, Settings};
use anim::Frame;
use img::Img;

const RAW: &[&str] = &[
    "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "pef", "srw",
];
const NATIVE: &[&str] = &[
    "jpg", "png", "apng", "webp", "gif", "bmp", "dib", "tiff", "ico", "cur", "icns", "heic",
    "heif", "avif", "jxr", "wdp", "dds", "svg", "svgz",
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
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("whirl-media.exe").is_file()))
        .unwrap_or(false)
}

pub(crate) fn readable(kind: &Kind) -> bool {
    kind.is_any(NATIVE) || kind.is_any(RAW) || (kind.is_any(RARE) && has_media())
}

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    if inputs.is_empty() || !inputs.iter().all(readable) {
        return Vec::new();
    }
    let mut all: Vec<Offer> = TARGETS
        .iter()
        .filter(|(id, _)| !inputs.iter().all(|k| k.ext() == *id))
        .map(|&(id, label)| {
            if id == "pdf" && count > 1 {
                let mut offer = Offer::format(id, label, "FileText");
                offer.join = true;
                let mut offer = offer.options(&[("one", "One PDF"), ("separate", "Separate")]);
                offer.options[1].join = false;
                offer.choose = true;
                offer
            } else {
                Offer::format(id, label, "Image")
            }
        })
        .collect();
    if has_media() {
        all.push(Offer::format("tga", "TGA", "Image"));
        all.push(Offer::format("qoi", "QOI", "Image"));
    }
    all.push(Offer::tool("resize", "Resize", "Scan").options(&[
        ("half", "Half"),
        ("double", "Double"),
        ("p25", "25%"),
        ("p75", "75%"),
        ("long1920", "1920 px"),
        ("long1280", "1280 px"),
    ]));
    all.push(Offer::tool("rotate", "Rotate", "RefreshCw").options(&[
        ("right", "Right"),
        ("left", "Left"),
        ("turn", "Half turn"),
        ("fliph", "Mirror"),
        ("flipv", "Upside down"),
    ]));
    all.push(Offer::tool("grey", "Greyscale", "Moon"));
    all.push(Offer::tool("compress", "Compress", "Minimize2").options(&[
        ("high", "High"),
        ("medium", "Medium"),
        ("low", "Low"),
        ("mb1", "Under 1 MB"),
        ("kb200", "Under 200 KB"),
    ]));
    all.push(Offer::tool("clean", "Remove info", "Trash2"));
    all.push(Offer::tool("trim", "Trim edges", "Minus"));
    if count > 1 {
        let mut join = Offer::tool("join", "Join", "LayoutGrid");
        join.join = true;
        all.push(join.options(&[
            ("down", "Below"),
            ("right", "Side by side"),
            ("long", "Long picture"),
        ]));
    }
    all
}

/// A decoded input. Still pictures have one frame.
pub(crate) struct Picture {
    pub frames: Vec<Frame>,
    pub icc: Vec<u8>,
}

impl Picture {
    fn still(img: Img, icc: Vec<u8>) -> Self {
        Self {
            frames: vec![Frame { img, delay_ms: 0 }],
            icc,
        }
    }

    fn map(&mut self, change: impl Fn(&Img) -> Img) {
        for frame in &mut self.frames {
            frame.img = change(&frame.img);
        }
    }
}

/// Lets FFmpeg read what Windows cannot: it writes a PNG into the output folder, which is read
/// and removed again.
fn through_media(source: &Path, ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let temp = ctx.output(source, "tmp.png");
    let args = [
        "-i".into(),
        source.as_os_str().to_owned(),
        "-frames:v".into(),
        "1".into(),
        temp.as_os_str().to_owned(),
    ];
    let result = ctx.media(&args, &mut |_| {}).and_then(|_| ctx.read(&temp));
    let _ = std::fs::remove_file(&temp);
    result
}

pub(crate) fn decode(source: &Path, ctx: &Ctx) -> Result<Picture, Error> {
    let kind = Kind::of(source);
    let file = ctx.read(source)?;
    let max = ctx.limits.pixels;
    if kind.is_any(&["svg", "svgz"]) {
        let img = svg::draw(&file, 1024, max, ctx.limits.unpacked)?;
        return Ok(Picture::still(img, Vec::new()));
    }
    if kind.is_any(RARE) {
        let (img, icc) = wic::decode(&through_media(source, ctx)?, false, max)?;
        return Ok(Picture::still(img, icc));
    }
    if file.starts_with(b"GIF8") {
        return Ok(Picture {
            frames: anim::read_gif(&file, max)?,
            icc: Vec::new(),
        });
    }
    if file.starts_with(b"\x89PNG")
        && let Some(frames) = anim::read_apng(&file, max)?
    {
        return Ok(Picture {
            frames,
            icc: Vec::new(),
        });
    }
    if file.starts_with(b"icns") {
        let png = icons::icns_largest_png(&file)
            .ok_or_else(|| Error::new("This icon file has no picture that can be read"))?;
        let (img, icc) = wic::decode(png, false, max)?;
        return Ok(Picture::still(img, icc));
    }
    match wic::decode(&file, kind.is_any(&["ico", "cur"]), max) {
        Ok((img, icc)) => Ok(Picture::still(img, icc)),
        // Windows without the WEBP extension.
        Err(error) if kind.ext() == "webp" => read_webp(&file, max).ok_or(error),
        Err(error) => Err(error),
    }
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
    format: &'a str,
    quality: u8,
    settings: &'a Settings<'a>,
    /// The source file, when its metadata is to be kept.
    metadata: Option<&'a [u8]>,
}

fn png_of(img: &Img, icc: &[u8]) -> Result<Vec<u8>, Error> {
    wic::encode(
        img,
        &wic::Options {
            format: wic::Format::Png,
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
        "jpg" => wic::Format::Jpg,
        "bmp" => wic::Format::Bmp,
        "tiff" => wic::Format::Tiff,
        "png" if picture.frames.len() > 1 => return anim::write_apng(&picture.frames),
        "png" => wic::Format::Png,
        "gif" => return anim::write_gif(&picture.frames),
        "webp" => {
            if first.w > 16_383 || first.h > 16_383 {
                return Err(Error::new("The picture is too large for WEBP"));
            }
            let mut out = Vec::new();
            let mut encoder = image_webp::WebPEncoder::new(&mut out);
            if !picture.icc.is_empty() {
                encoder.set_icc_profile(picture.icc.clone());
            }
            encoder
                .encode(&first.px, first.w, first.h, image_webp::ColorType::Rgba8)
                .map_err(|_| Error::new("The picture could not be written as WEBP"))?;
            return Ok(out);
        }
        "ico" => {
            let entries = ico_sizes(write.settings.text("ico.sizes"))
                .into_iter()
                .map(|s| Ok((s, png_of(&square(first, s), &[])?)))
                .collect::<Result<Vec<_>, Error>>()?;
            return Ok(icons::ico(&entries));
        }
        "icns" => {
            let long = first.w.max(first.h);
            let entries = icons::ICNS_TYPES
                .iter()
                // No size is made up by enlarging, except that the smallest is always there.
                .filter(|(_, s)| *s <= long.max(16))
                .map(|&(kind, s)| Ok((kind, png_of(&square(first, s), &[])?)))
                .collect::<Result<Vec<_>, Error>>()?;
            return Ok(icons::icns(&entries));
        }
        _ => return Err(Error::new("This format cannot be written")),
    };
    let mut img = first.clone();
    if format == wic::Format::Jpg {
        img.flatten(background(write.settings));
    }
    wic::encode(
        &img,
        &wic::Options {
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

fn save(ctx: &Ctx, source: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    let path = ctx.output(source, ext);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// TGA and QOI, which Windows cannot write: FFmpeg makes them from a PNG.
fn write_through_media(
    ctx: &Ctx,
    source: &Path,
    ext: &str,
    picture: &Picture,
) -> Result<PathBuf, Error> {
    let temp = save(
        ctx,
        source,
        "tmp.png",
        &png_of(&picture.frames[0].img, &[])?,
    )?;
    let path = ctx.output(source, ext);
    let args = [
        "-i".into(),
        temp.as_os_str().to_owned(),
        path.as_os_str().to_owned(),
    ];
    let result = ctx.media(&args, &mut |_| {});
    let _ = std::fs::remove_file(&temp);
    result.map(|_| path)
}

/// Compresses at a level, or until the file is within a size.
fn compress(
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
        _ if clear => "png",
        _ => "jpg",
    };
    for _ in 0..40 {
        let bytes = encode(
            &picture,
            &Write {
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
            format,
            quality: job.settings.number("jpg.quality") as u8,
            settings: &job.settings,
            metadata: None,
        },
    )?;
    Ok(vec![save(ctx, &job.inputs[0], format, &bytes)?])
}

pub fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    if job.to == "pdf" {
        return crate::pdf::from_pictures(job, ctx);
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
            _ => None,
        };
        if let Some(bytes) = stripped {
            return Ok(vec![save(ctx, source, kind.ext(), &bytes)?]);
        }
    }
    let mut picture = decode(source, ctx)?;
    ctx.progress(0.5);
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
                "left" => i.rotate(3),
                "turn" => i.rotate(2),
                "fliph" => i.flip_horizontal(),
                "flipv" => i.flip_vertical(),
                _ => i.rotate(1),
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
            let (ext, bytes) = compress(picture, same_format(&kind), option, &job.settings)?;
            return Ok(vec![save(ctx, source, &ext, &bytes)?]);
        }
        target => {
            apply_settings(&mut picture, &job.settings, max)?;
            if target == "tga" || target == "qoi" {
                return Ok(vec![write_through_media(ctx, source, target, &picture)?]);
            }
            target
        }
    };
    let keep = job.to != "clean" && job.settings.toggle("picture.metadata");
    let original = if keep { Some(ctx.read(source)?) } else { None };
    let bytes = encode(
        &picture,
        &Write {
            format,
            quality: job.settings.number("jpg.quality") as u8,
            settings: &job.settings,
            metadata: original.as_deref(),
        },
    )?;
    Ok(vec![save(ctx, source, format, &bytes)?])
}
