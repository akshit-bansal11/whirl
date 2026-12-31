//! Documents, sheets and slides to PDF: a clean layout of the content, not a copy of how Word
//! shows it. `shape` asks the system for lines, `flow` puts them on pages.

mod flow;
mod font;
mod object;
mod picture;
mod shape;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::Data::Pdf::PdfDocument;
#[cfg(windows)]
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
#[cfg(windows)]
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::doc::Block;
use super::pack::Pack;
use super::{document, sheet};
use crate::{Ctx, Error, Input, Job, Kind, Offer, Setting};

pub const PAPER: Setting = Setting {
    key: "doc.paper",
    group: "Documents to PDF",
    label: "Page size (a clean layout, not an exact copy of Word's)",
    input: Input::Choice {
        choices: &[
            ("source", "As in the document, else A4"),
            ("a4", "A4"),
            ("letter", "Letter"),
        ],
        default: "source",
    },
};

pub const MARGIN: Setting = Setting {
    key: "doc.margin",
    group: "Documents to PDF",
    label: "Margin (points)",
    input: Input::Number {
        min: 0,
        max: 144,
        default: 56,
    },
};

const A4: (f32, f32) = (595.3, 841.9);
const LETTER: (f32, f32) = (612.0, 792.0);
const SHEETS: &[&str] = &["xlsx", "xlsm", "xls", "xlsb", "ods", "csv", "tsv"];
const SLIDES: &[&str] = &["pptx", "odp"];

/// Whether an input of this kind can become a PDF here.
pub fn reads(kind: &str) -> bool {
    SHEETS.contains(&kind) || !document::targets(kind).is_empty()
}

/// Why no PDF can be written here: on Linux, a system without fonts.
#[cfg(all(unix, not(target_os = "macos")))]
fn off() -> Option<String> {
    shape::unavailable().map(String::from)
}

#[cfg(any(windows, target_os = "macos"))]
fn off() -> Option<String> {
    None
}

pub fn offers(inputs: &[Kind]) -> Option<Offer> {
    (!inputs.is_empty() && inputs.iter().all(|k| reads(k.ext()))).then(|| {
        let offer = Offer::format("pdf", "PDF", "lib:docs").options(&[
            ("a4", "Clean A4", "lib:rectangle-vertical"),
            ("letter", "Clean Letter", "lib:scroll-text"),
        ]);
        Offer {
            off: off(),
            ..offer
        }
    })
}

/// A length such as `21cm` in points.
fn length(text: &str) -> Option<f32> {
    let split = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(split);
    let per = match unit {
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "in" => 72.0,
        "pt" => 1.0,
        _ => return None,
    };
    Some(number.parse::<f32>().ok()? * per)
}

fn find<'a>(e: &'a super::xml::Elem, local: &str) -> Option<&'a super::xml::Elem> {
    // The reader refuses deeply nested XML, so this cannot run away.
    e.elems()
        .find_map(|c| (c.local() == local).then_some(c).or_else(|| find(c, local)))
}

/// The page size a document states, in points.
fn stated(bytes: &[u8], kind: &str) -> Option<(f32, f32)> {
    let (part, element, names, scale) = match kind {
        "docx" | "docm" => ("word/document.xml", "pgSz", ["w", "h"], 1.0 / 20.0),
        "pptx" => (
            "ppt/presentation.xml",
            "sldSz",
            ["cx", "cy"],
            1.0 / 12_700.0,
        ),
        "odt" | "odp" => (
            "styles.xml",
            "page-layout-properties",
            ["page-width", "page-height"],
            1.0,
        ),
        _ => return None,
    };
    let root = Pack::open(bytes.to_vec()).ok()?.xml(part).ok()?;
    let element = find(&root, element)?;
    let side = |name: &str| {
        let value = element.attr(name)?;
        value
            .parse::<f32>()
            .ok()
            .map(|n| n * scale)
            .or_else(|| length(value))
            .filter(|n| (72.0..=14_400.0).contains(n))
    };
    Some((side(names[0])?, side(names[1])?))
}

/// Opens a PDF with the system's own reader and counts its pages.
#[cfg(target_os = "macos")]
fn page_count(bytes: &[u8]) -> Option<u32> {
    crate::pdf::page_count(bytes)
}

/// No system reader on Linux: the file is read again as any PDF is.
#[cfg(all(unix, not(target_os = "macos")))]
fn page_count(bytes: &[u8]) -> Option<u32> {
    let pages = lopdf::Document::load_mem(bytes).ok()?.get_pages().len();
    u32::try_from(pages).ok()
}

/// Opens a PDF with the system's own reader and counts its pages.
#[cfg(windows)]
fn page_count(bytes: &[u8]) -> Option<u32> {
    open(bytes).and_then(|d| d.PageCount()).ok()
}

#[cfg(windows)]
fn open(bytes: &[u8]) -> windows::core::Result<PdfDocument> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

/// The PDF of one input.
fn make(job: &Job, ctx: &Ctx, source: &Path, bytes: Vec<u8>) -> Result<(Vec<u8>, u32), Error> {
    let kind = Kind::of(source);
    let kind = kind.ext();
    // SAFETY: COM for the pictures and Windows' PDF reader; setting it up twice is harmless.
    #[cfg(windows)]
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let slides = SLIDES.contains(&kind);
    let paper = match job.option.unwrap_or_else(|| job.settings.text("doc.paper")) {
        "a4" => A4,
        "letter" => LETTER,
        _ => stated(&bytes, kind).unwrap_or(A4),
    };
    let margin = job.settings.number("doc.margin") as f32;
    let margin = if slides { margin.min(36.0) } else { margin };
    // Room for text whatever was asked.
    let margin = margin.min(paper.0.min(paper.1) / 4.0);
    let title = source.file_stem().unwrap_or_default().to_string_lossy();
    let mut flow = flow::Flow::new(ctx, paper, margin)?;
    if SHEETS.contains(&kind) {
        let sheets = if kind == "csv" || kind == "tsv" {
            let tab = (kind == "tsv").then_some('\t');
            vec![sheet::read_csv(&bytes, tab, "").map_err(Error)?]
        } else {
            sheet::read_book(bytes).map_err(Error)?
        };
        ctx.progress(0.1);
        flow.sheets(&sheets)?;
    } else {
        let blocks: Vec<Block> = document::load(bytes, kind).map_err(Error)?;
        ctx.progress(0.1);
        flow.document(&blocks)?;
    }
    flow.finish(&title)
}

pub fn run(job: &Job, ctx: &Ctx, source: &Path, bytes: Vec<u8>) -> Result<Vec<PathBuf>, Error> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(why) = shape::unavailable() {
        return Err(Error::new(why));
    }
    let (pdf, pages) = make(job, ctx, source, bytes)?;
    // Done only if the system opens it again with every page.
    if page_count(&pdf) != Some(pages) {
        return Err(Error::new("The PDF could not be written"));
    }
    Ok(vec![super::save(ctx, source, "pdf", &pdf)?])
}
