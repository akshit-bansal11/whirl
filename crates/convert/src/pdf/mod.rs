//! PDF: pictures to PDF, PDF to pictures and text, and page tools.

mod edit;
mod office;
mod pages;
#[cfg(windows)]
mod render;
#[cfg(target_os = "macos")]
#[path = "coregraphics.rs"]
mod render;
#[cfg(target_os = "macos")]
pub(crate) use render::page_count;
/// One page drawn, for the tests of the documents written here.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn draw(file: &[u8], index: u32, dpi: u32) -> Vec<u8> {
    let pages = render::Pages::open(file).expect("opens");
    pages.png(index, dpi, 1 << 26).expect("drawn")
}
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "poppler.rs"]
mod render;
#[cfg(test)]
mod tests;
mod write;

use std::path::{Path, PathBuf};

use lopdf::Document;

use crate::picture::{self, img::Img, meta, system};
use crate::{Ctx, Error, Family, Input, Job, Kind, Offer, Setting};

const SETTINGS: &[Setting] = &[
    Setting {
        key: "pdf.paper",
        group: "PDF",
        label: "Page size for pictures",
        input: Input::Choice {
            choices: &[
                ("fit", "Fit the picture"),
                ("a4", "A4"),
                ("letter", "Letter"),
            ],
            default: "fit",
        },
    },
    Setting {
        key: "pdf.margin",
        group: "PDF",
        label: "Margin (points)",
        input: Input::Number {
            min: 0,
            max: 144,
            default: 0,
        },
    },
    Setting {
        key: "pdf.dpi",
        group: "PDF",
        label: "DPI for pages to pictures",
        input: Input::Number {
            min: 36,
            max: 600,
            default: 150,
        },
    },
    Setting {
        key: "pdf.compress_dpi",
        group: "PDF",
        label: "DPI of pictures when compressing",
        input: Input::Number {
            min: 36,
            max: 600,
            default: 150,
        },
    },
    Setting {
        key: "pdf.pages",
        group: "PDF",
        label: "Page range (for example 1-3,5)",
        input: Input::Text {
            max: 100,
            default: "",
        },
    },
];

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: SETTINGS,
};

pub fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    if inputs.is_empty() || !inputs.iter().all(|k| k.ext() == "pdf") {
        return Vec::new();
    }
    let mut all = vec![
        Offer::format("jpg", "JPG", "lib:file-image"),
        Offer::format("docx", "DOCX", "lib:file-type"),
        Offer::format("png", "PNG", "lib:image"),
        Offer::format("tiff", "TIFF", "lib:layers"),
        Offer::format("txt", "TXT", "lib:align-left"),
        Offer::format("html", "HTML", "lib:file-code"),
    ];
    // The most used edits first.
    if count > 1 {
        let mut merge = Offer::tool("merge", "Merge", "lib:combine");
        merge.join = true;
        all.push(merge);
    }
    all.push(Offer::tool("split", "Split pages", "lib:scissors"));
    all.push(
        Offer::tool("compress", "Compress", "lib:compress").options(&[
            ("high", "High", "lib:signal-high"),
            ("medium", "Medium", "lib:signal-medium"),
            ("low", "Low", "lib:signal-low"),
        ]),
    );
    all.push(crate::turns::rotate());
    all.push(
        Offer::tool("pages", "Keep pages", "lib:keep-pages").options(&[
            ("range", "Range from settings", "lib:filter"),
            ("odd", "Odd", "lib:tally-1"),
            ("even", "Even", "lib:tally-2"),
            ("reverse", "Reverse", "lib:sort"),
            ("first", "First", "lib:chevron-first"),
        ]),
    );
    all.push(Offer::tool("clean", "Remove info", "lib:eraser"));
    all.push(
        Offer::tool("grey", "Greyscale", "lib:greyscale").options(&[(
            "look",
            "Looks and prints grey; colour data stays",
            "lib:greyscale",
        )]),
    );
    all.push(
        Offer::tool("sheet", "Pages a sheet", "lib:grid")
            .options(&[("two", "2", "lib:columns"), ("four", "4", "lib:grid-2x2")]),
    );
    drawing(&mut all);
    all
}

/// Pictures of pages need poppler on Linux, and `whirl-media` for the two it cannot write itself.
#[cfg(all(unix, not(target_os = "macos")))]
fn drawing(offers: &mut Vec<Offer>) {
    offers.retain(|o| !matches!(o.id, "jpg" | "tiff") || system::writes(o.id));
    if !render::installed() {
        for offer in offers {
            if matches!(offer.id, "jpg" | "png" | "tiff") {
                offer.off = Some(render::MISSING.to_owned());
            }
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn drawing(_: &mut Vec<Offer>) {}

fn save(ctx: &Ctx, source: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    let path = ctx.output(source, ext);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn check_cancel(ctx: &Ctx) -> Result<(), Error> {
    if ctx.cancelled() {
        Err(Error::new("Conversion cancelled"))
    } else {
        Ok(())
    }
}

/// The page pictures of one input. A JPG that needs no change goes in as it is.
fn page_pictures(source: &Path, job: &Job, ctx: &Ctx) -> Result<Vec<write::Picture>, Error> {
    let settings = &job.settings;
    let unchanged = settings.text("picture.resize") == "none"
        && settings.text("picture.rotate") == "0"
        && settings.text("picture.flip") == "none"
        && !settings.toggle("picture.grey");
    if unchanged && Kind::of(source).ext() == "jpg" {
        let file = ctx.read(source)?;
        if let Some(info) = meta::jpeg(&file)
            && matches!(info.components, 1 | 3)
            && u64::from(info.w) * u64::from(info.h) <= ctx.limits.pixels
        {
            let file = if settings.toggle("picture.metadata") {
                file
            } else {
                meta::strip_jpeg(&file).ok_or_else(|| Error::new("This picture is damaged"))?
            };
            return Ok(vec![write::Picture {
                w: info.w,
                h: info.h,
                icc: info.icc,
                orientation: info.orientation,
                data: write::Data::Jpeg {
                    file,
                    components: info.components,
                },
            }]);
        }
    }
    let mut decoded = picture::decode(source, ctx)?;
    if !decoded.pages {
        picture::first_frame_only(&mut decoded, &Kind::of(source))?;
    }
    picture::apply_settings(&mut decoded, settings, ctx.limits.pixels)?;
    let icc = decoded.icc;
    Ok(decoded
        .frames
        .into_iter()
        .map(|frame| {
            let img: Img = frame.img;
            write::Picture {
                w: img.w,
                h: img.h,
                icc: icc.clone(),
                orientation: 1,
                data: write::Data::Rgb {
                    alpha: (!img.opaque())
                        .then(|| img.px.as_chunks::<4>().0.iter().map(|p| p[3]).collect()),
                    rgb: img
                        .px
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[0], p[1], p[2]])
                        .collect(),
                },
            }
        })
        .collect())
}

/// The "pdf" offer of the picture family: one PDF of all inputs, one job each otherwise.
pub(crate) fn from_pictures(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let mut pictures = Vec::new();
    let mut total = 0;
    for (i, source) in job.inputs.iter().enumerate() {
        check_cancel(ctx)?;
        for picture in page_pictures(source, job, ctx)? {
            total += u64::from(picture.w) * u64::from(picture.h);
            if pictures.len() >= ctx.limits.pages as usize || total > 4 * ctx.limits.pixels {
                return Err(Error::new("Too many pictures for one PDF"));
            }
            pictures.push(picture);
        }
        ctx.progress((i + 1) as f32 / (job.inputs.len() + 1) as f32);
    }
    let paper = match job.settings.text("pdf.paper") {
        "a4" => write::Paper::A4,
        "letter" => write::Paper::Letter,
        _ => write::Paper::Fit,
    };
    let bytes = write::pdf(&pictures, paper, job.settings.number("pdf.margin") as f32);
    edit::open(&bytes, &ctx.limits)?;
    Ok(vec![save(ctx, &job.inputs[0], "pdf", &bytes)?])
}

fn to_pictures(job: &Job, ctx: &Ctx, file: &[u8]) -> Result<Vec<PathBuf>, Error> {
    let source = &job.inputs[0];
    let count = edit::open(file, &ctx.limits)?.get_pages().len() as u32;
    let range = job.settings.text("pdf.pages");
    let selected = pages::select(range, count)
        .ok_or_else(|| Error::new("The page range does not fit this PDF"))?;
    let dpi = job.settings.number("pdf.dpi") as u32;
    let drawn = render::Pages::open(file)?;
    let mut outputs = Vec::new();
    for (i, &number) in selected.iter().enumerate() {
        check_cancel(ctx)?;
        let mut bytes = drawn.png(number - 1, dpi, ctx.limits.pixels)?;
        if job.to != "png" {
            let (img, _) = system::decode(&bytes, false, ctx.limits.pixels)?;
            bytes = system::encode(
                &img,
                &system::Options {
                    format: if job.to == "jpg" {
                        system::Format::Jpg
                    } else {
                        system::Format::Tiff
                    },
                    quality: 90,
                    tiff: 4,
                    dpi: f64::from(dpi),
                    icc: &[],
                    metadata: None,
                },
            )?;
        }
        outputs.push(save(ctx, source, job.to, &bytes)?);
        ctx.progress((i + 1) as f32 / selected.len() as f32);
    }
    Ok(outputs)
}

/// Bytes of page content that one job may unpack in all.
fn unpack_budget(ctx: &Ctx) -> usize {
    ctx.limits.unpacked.min(256 << 20) as usize
}

fn extract(doc: &Document, ctx: &Ctx, with_pictures: bool) -> Result<Vec<office::Page>, Error> {
    let numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut out = Vec::new();
    let mut size = 0;
    let mut budget = unpack_budget(ctx);
    for (i, &number) in numbers.iter().enumerate() {
        check_cancel(ctx)?;
        if let Some(&id) = doc.get_pages().get(&number) {
            edit::content(doc, id, &mut budget)?;
        }
        let mut page = office::Page {
            // A page without fonts has no text.
            text: doc
                .extract_text_with_limit(&[number], unpack_budget(ctx))
                .unwrap_or_default(),
            pictures: Vec::new(),
        };
        size += page.text.len() as u64;
        if with_pictures
            && let Some(&id) = doc.get_pages().get(&number)
            && let Ok(images) = doc.get_page_images(id)
        {
            // Only JPEG pictures, which need no conversion.
            for image in images {
                if image.filters.as_deref() == Some(&["DCTDecode".to_owned()]) {
                    size += image.content.len() as u64;
                    if size > 512 << 20 {
                        return Err(Error::new("The document is too large"));
                    }
                    let (w, h) = (image.width.max(1) as u32, image.height.max(1) as u32);
                    page.pictures.push((w, h, image.content.to_vec()));
                }
            }
        }
        if size > 512 << 20 {
            return Err(Error::new("The document is too large"));
        }
        out.push(page);
        ctx.progress((i + 1) as f32 / numbers.len() as f32);
    }
    if out
        .iter()
        .all(|p| p.text.trim().is_empty() && p.pictures.is_empty())
    {
        return Err(Error::new(
            "No text was found. The pages may be scanned pictures",
        ));
    }
    Ok(out)
}

fn shrink(
    jpeg: &[u8],
    long_edge: u32,
    quality: u8,
    max_pixels: u64,
) -> Option<(u32, u32, Vec<u8>)> {
    let (img, icc) = system::decode(jpeg, false, max_pixels).ok()?;
    // Stored as it lies in the file, so EXIF turning must not be applied.
    if meta::jpeg(jpeg)?.orientation != 1 {
        return None;
    }
    let long = img.w.max(img.h);
    let img = if long > long_edge {
        let fit = |v: u32| (u64::from(v) * u64::from(long_edge) / u64::from(long)) as u32;
        img.resize(fit(img.w), fit(img.h))
    } else {
        img
    };
    let file = system::encode(
        &img,
        &system::Options {
            format: system::Format::Jpg,
            quality,
            tiff: 0,
            dpi: 0.0,
            icc: &icc,
            metadata: None,
        },
    )
    .ok()?;
    Some((img.w, img.h, file))
}

pub fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let source = &job.inputs[0];
    let option = job.option.unwrap_or_default();
    if job.to == "merge" {
        let mut documents = Vec::new();
        let mut total = 0;
        for input in job.inputs {
            check_cancel(ctx)?;
            let file = ctx.read(input)?;
            total += file.len() as u64;
            if total > ctx.limits.input {
                return Err(Error::new("The files are too large together"));
            }
            documents.push(edit::open(&file, &ctx.limits)?);
        }
        let bytes = edit::save(edit::merge(documents)?)?;
        edit::open(&bytes, &ctx.limits)?;
        return Ok(vec![save(ctx, source, "pdf", &bytes)?]);
    }
    let file = ctx.read(source)?;
    if matches!(job.to, "png" | "jpg" | "tiff") {
        return to_pictures(job, ctx, &file);
    }
    let mut doc = edit::open(&file, &ctx.limits)?;
    let count = doc.get_pages().len() as u32;
    match job.to {
        "txt" => {
            let text = office::txt(&extract(&doc, ctx, false)?);
            return Ok(vec![save(ctx, source, "txt", text.as_bytes())?]);
        }
        "html" => {
            let text = office::html(&extract(&doc, ctx, false)?);
            return Ok(vec![save(ctx, source, "html", text.as_bytes())?]);
        }
        "docx" => {
            let bytes = office::docx(&extract(&doc, ctx, true)?);
            return Ok(vec![save(ctx, source, "docx", &bytes)?]);
        }
        "split" => {
            let ids = edit::page_ids(&doc);
            let mut outputs = Vec::new();
            // ponytail: copies the document for each page; extract objects if this gets slow.
            for (i, &id) in ids.iter().enumerate() {
                check_cancel(ctx)?;
                let mut one = doc.clone();
                edit::arrange(&mut one, &[id], unpack_budget(ctx))?;
                outputs.push(save(ctx, source, "pdf", &edit::save(one)?)?);
                ctx.progress((i + 1) as f32 / ids.len() as f32);
            }
            return Ok(outputs);
        }
        "pages" => {
            let range = match option {
                "odd" | "even" | "reverse" => option,
                "first" => "1",
                _ => job.settings.text("pdf.pages"),
            };
            let ids = edit::page_ids(&doc);
            let chosen: Vec<_> = pages::select(range, count)
                .ok_or_else(|| Error::new("The page range does not fit this PDF"))?
                .into_iter()
                .filter_map(|n| ids.get(n as usize - 1).copied())
                .collect();
            edit::arrange(&mut doc, &chosen, unpack_budget(ctx))?;
        }
        "rotate" => edit::rotate(
            &mut doc,
            match option {
                "l90" => 270,
                "l180" | "r180" => 180,
                _ => 90,
            },
        ),
        "sheet" => {
            let each = if option == "four" { 4 } else { 2 };
            edit::n_up(&mut doc, each, &mut unpack_budget(ctx))?;
        }
        "compress" => {
            let (dpi, quality) = match option {
                "high" => (200, 85),
                "medium" => (150, 70),
                "low" => (96, 50),
                _ => (
                    job.settings.number("pdf.compress_dpi").unsigned_abs() as u32,
                    70,
                ),
            };
            // The long edge of an A4 page, 11.7 inches.
            let long_edge = dpi * 117 / 10;
            let max = ctx.limits.pixels;
            edit::compress(&mut doc, &mut |jpeg| shrink(jpeg, long_edge, quality, max));
        }
        "grey" => edit::greyscale(&mut doc, &mut unpack_budget(ctx))?,
        "clean" => {
            if !edit::clean(&mut doc) {
                ctx.note("Some pictures may still hold info");
            }
        }
        _ => return Err(Error::new("These files cannot be converted like that")),
    }
    let bytes = edit::save(doc)?;
    edit::open(&bytes, &ctx.limits)?;
    if job.to == "compress" && bytes.len() >= file.len() {
        // The name is the only way to tell the person that nothing was gained.
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let name = PathBuf::from(format!("{stem} (already small).pdf"));
        return Ok(vec![save(ctx, &name, "pdf", &file)?]);
    }
    Ok(vec![save(ctx, source, "pdf", &bytes)?])
}
