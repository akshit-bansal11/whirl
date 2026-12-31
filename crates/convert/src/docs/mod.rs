//! Documents, sheets and data. Each has one model in the middle, so every reader serves every
//! writer.

pub(crate) mod archive;
pub(crate) mod base64;
pub(crate) mod csv;
mod data;
mod doc;
mod document;
mod font;
mod layout;
mod markup;
mod mobi;
pub(crate) mod pack;
#[cfg(any(windows, target_os = "macos"))]
mod pdf_out;

/// Writing a PDF needs a text shaper, which Windows and macOS give here.
#[cfg(not(any(windows, target_os = "macos")))]
mod pdf_out {
    use std::path::{Path, PathBuf};

    use crate::contract::not_here;
    use crate::{Ctx, Error, Job, Kind, Offer};

    pub fn offers(_: &[Kind]) -> Option<Offer> {
        None
    }

    pub fn run(_: &Job, _: &Ctx, _: &Path, _: Vec<u8>) -> Result<Vec<PathBuf>, Error> {
        Err(not_here())
    }
}
mod read;
#[cfg(test)]
mod samples;
mod sheet;
pub(crate) mod text;
mod write;
pub(crate) mod xml;

use std::path::{Path, PathBuf};

use crate::{Ctx, Error, Family, Input, Job, Kind, Offer, Setting};

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: &[
        #[cfg(any(windows, target_os = "macos"))]
        pdf_out::PAPER,
        #[cfg(any(windows, target_os = "macos"))]
        pdf_out::MARGIN,
        Setting {
            key: "archive.level",
            group: "Archives",
            label: "Compression",
            input: Input::Choice {
                choices: &[
                    ("store", "None"),
                    ("normal", "Normal"),
                    ("best", "Smallest"),
                ],
                default: "normal",
            },
        },
        Setting {
            key: "csv.separator",
            group: "CSV",
            label: "Separator",
            input: Input::Choice {
                choices: &[
                    ("comma", "Comma"),
                    ("semicolon", "Semicolon"),
                    ("tab", "Tab"),
                    ("pipe", "Pipe"),
                ],
                default: "comma",
            },
        },
        Setting {
            key: "csv.encoding",
            group: "CSV",
            label: "Encoding",
            input: Input::Choice {
                choices: &[
                    ("utf8", "UTF-8"),
                    ("utf8bom", "UTF-8 with BOM"),
                    ("utf16", "UTF-16"),
                    ("ansi", "ANSI"),
                ],
                default: "utf8bom",
            },
        },
        Setting {
            key: "sheet.which",
            group: "Sheets",
            label: "Sheets to write to CSV and TSV",
            input: Input::Choice {
                choices: &[("all", "All"), ("first", "The first")],
                default: "all",
            },
        },
    ],
};

const BOOKS: &[&str] = &["xlsx", "xlsm", "xls", "xlsb", "ods"];
/// What can go into a comic book.
const PAGES: &[&str] = &["jpg", "png", "gif", "webp", "bmp", "tiff", "avif", "jxl"];

/// What one kind of input can become, best first.
fn targets(kind: &str) -> &'static [&'static str] {
    match kind {
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" => &["xlsx", "csv", "ods", "tsv", "json", "html"],
        "csv" | "tsv" => &[
            "xlsx", "csv", "ods", "tsv", "json", "html", "jsonl", "yaml", "xml",
        ],
        "json" | "jsonl" | "yaml" | "xml" | "toml" => {
            &["json", "yaml", "csv", "xml", "toml", "jsonl"]
        }
        _ => &[],
    }
}

fn offer(id: &'static str) -> Offer {
    match id {
        "xlsx" => Offer::format(id, "XLSX", "FileSpreadsheet"),
        "ods" => Offer::format(id, "ODS", "Sheet"),
        "csv" => Offer::format(id, "CSV", "Table").options(&[
            ("comma", "Comma", "Dot"),
            ("semicolon", "Semicolon", "Tally2"),
            ("tab", "Tab", "ArrowRightToLine"),
            ("pipe", "Pipe", "SeparatorVertical"),
        ]),
        "tsv" => Offer::format(id, "TSV", "Rows3"),
        "json" => Offer::format(id, "JSON", "Braces").options(&[
            ("format", "Formatted", "IndentIncrease"),
            ("minify", "Minified", "Minimize2"),
        ]),
        "jsonl" => Offer::format(id, "JSONL", "Brackets"),
        "yaml" => Offer::format(id, "YAML", "ListTree"),
        "toml" => Offer::format(id, "TOML", "Settings"),
        "xml" => Offer::format(id, "XML", "Code"),
        _ => Offer::format("html", "HTML", "FileCode"),
    }
}

const PACKED: &[&str] = &["zip", "7z", "tar", "tar.gz", "tar.xz", "tar.zst"];

fn packed(id: &'static str) -> Offer {
    let label = match id {
        "zip" => "ZIP",
        "7z" => "7Z",
        "tar" => "TAR",
        "tar.gz" => "TAR.GZ",
        "tar.xz" => "TAR.XZ",
        _ => "TAR.ZST",
    };
    let icon = match id {
        "zip" => "Archive",
        "7z" => "FileArchive",
        "tar" => "Package",
        "tar.gz" => "Box",
        "tar.xz" => "Boxes",
        _ => "Container",
    };
    Offer::format(id, label, icon)
}

fn archive_offers(inputs: &[Kind]) -> Vec<Offer> {
    // A comic book is a ZIP of pictures, so unpacking it gives them.
    let mut offers = vec![if inputs.iter().all(|k| k.ext() == "cbz") {
        Offer::format("extract", "Pictures out", "Images")
    } else {
        Offer::format("extract", "Extract", "FolderOpen")
    }];
    offers.extend(
        PACKED
            .iter()
            .filter(|id| **id != "7z" || archive::has_tar())
            .filter(|id| !inputs.iter().all(|k| k.ext() == **id))
            .map(|id| packed(id)),
    );
    offers
}

/// Any files together, whatever they are.
fn together(count: usize) -> Vec<Offer> {
    if count < 2 {
        return Vec::new();
    }
    ["zip", "7z"]
        .into_iter()
        .filter(|id| *id != "7z" || archive::has_tar())
        .map(|id| Offer {
            join: true,
            ..packed(id)
        })
        .collect()
}

/// Extract, repack, or put any files together.
fn archives(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let level = job.settings.text("archive.level");
    let source = &job.inputs[0];
    let kind = Kind::of(source);
    let repack = kind.is_any(archive::ARCHIVES) && job.inputs.len() == 1;
    let level = if job.to == "cbz" { "store" } else { level };
    // What Windows knows about where the archive came from goes to what comes out of it.
    let mark = archive::mark_of(job.inputs)?;
    // A result that cannot carry the mark is not left behind.
    let keep_mark = |target: &Path| {
        archive::mark(target, mark.as_deref()).inspect_err(|_| {
            let _ = std::fs::remove_file(target);
        })
    };
    if job.to != "extract" && !repack {
        let target = ctx.output(source, job.to);
        packed_into(ctx, job.inputs, job.to, level, &target)?;
        keep_mark(&target)?;
        return Ok(vec![target]);
    }
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(".tar").unwrap_or(&name);
    let folder = ctx.output(source, "d").with_file_name(name);
    let mut root = folder.clone();
    let mut n = 1;
    while root.symlink_metadata().is_ok() {
        n += 1;
        root = folder.with_file_name(format!("{name} ({n})"));
    }
    std::fs::create_dir(&root)?;
    let done = archive::extract(ctx, source, kind.ext(), &root).and_then(|links| {
        match links {
            0 => {}
            1 => ctx.note("1 link left out"),
            _ => ctx.note(&format!("{links} links left out")),
        }
        if job.to == "extract" {
            archive::mark(&root, mark.as_deref())?;
            return Ok(root.clone());
        }
        let parts: Vec<PathBuf> = std::fs::read_dir(&root)?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        let target = ctx.output(source, job.to);
        packed_into(ctx, &parts, job.to, level, &target)?;
        keep_mark(&target)?;
        Ok(target)
    });
    // The unpacked folder is ours: it stays only as the result of a good extraction.
    if done.as_ref().map_or(true, |made| *made != root) {
        std::fs::remove_dir_all(&root)?;
    }
    Ok(vec![done?])
}

/// Writes an archive and opens it again; a bad one does not stay.
fn packed_into(
    ctx: &Ctx,
    inputs: &[PathBuf],
    to: &str,
    level: &str,
    target: &Path,
) -> Result<(), Error> {
    archive::create(ctx, inputs, to, level, target)
        .and_then(|count| archive::verify(ctx, target, to, count))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(target);
        })
}

fn offers(inputs: &[Kind], count: usize) -> Vec<Offer> {
    let Some(first) = inputs.first() else {
        return Vec::new();
    };
    if inputs.iter().all(|k| k.is_any(archive::ARCHIVES)) {
        if !archive::has_tar()
            && inputs
                .iter()
                .any(|k| k.is_any(&["7z", "rar", "iso", "cab"]))
        {
            return Vec::new();
        }
        return archive_offers(inputs);
    }
    if inputs.iter().all(font::is_font) {
        return font::offers(inputs);
    }
    let mut offers: Vec<Offer> = targets(first.ext())
        .iter()
        .filter(|id| inputs.iter().all(|k| targets(k.ext()).contains(id)))
        .filter(|id| !inputs.iter().all(|k| k.ext() == **id))
        .map(|id| offer(id))
        .collect();
    offers.extend(document::offers(inputs));
    if inputs.iter().all(|k| k.is_any(PAGES)) {
        offers.push(Offer {
            join: true,
            ..Offer::format("cbz", "CBZ", "BookOpen")
        });
    }
    if let Some(pdf) = pdf_out::offers(inputs) {
        offers.insert(0, pdf);
    }
    // Only JSON can be laid out again without changing what it says.
    if inputs.iter().all(|k| k.ext() == "json") {
        offers.push(Offer::tool("format", "Format", "IndentIncrease"));
        offers.push(Offer::tool("minify", "Minify", "Minimize2"));
    }
    offers.extend(together(count));
    offers
}

fn separator(name: &str) -> char {
    match name {
        "semicolon" => ';',
        "tab" => '\t',
        "pipe" => '|',
        _ => ',',
    }
}

fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    if job.to == "extract" || job.to == "cbz" || PACKED.contains(&job.to) {
        return archives(job, ctx);
    }
    let mut outputs = Vec::new();
    for source in job.inputs {
        let bytes = ctx.read(source)?;
        let kind = Kind::of(source);
        if kind.is_any(BOOKS) && sheet::has_formulas(&bytes).map_err(Error)? {
            ctx.note("Values only");
        }
        outputs.extend(if font::is_font(&kind) {
            vec![font::convert(job, ctx, source, &bytes)?]
        } else if job.to == "pdf" {
            pdf_out::run(job, ctx, source, bytes)?
        } else if document::targets(kind.ext()).is_empty() {
            convert(job, ctx, source, bytes)?
        } else {
            document::convert(job, ctx, source, bytes)?
        });
        ctx.progress(1.0);
    }
    Ok(outputs)
}

fn save(ctx: &Ctx, source: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    if ctx.cancelled() {
        return Err(Error::new("Conversion cancelled"));
    }
    let path = ctx.output(source, ext);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn convert(job: &Job, ctx: &Ctx, source: &Path, bytes: Vec<u8>) -> Result<Vec<PathBuf>, Error> {
    let from = Kind::of(source);
    let from = from.ext();
    let to = job.to;
    if from == "json" && (job.to == "format" || job.to == "minify") {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        // Refuses nesting deeper than 128, so the layout cannot grow without bound.
        serde_json::from_slice::<serde::de::IgnoredAny>(bytes)
            .map_err(|_| Error::new("This is not valid JSON"))?;
        let limit = usize::try_from(ctx.limits.input).unwrap_or(usize::MAX);
        let out = layout::lay_out(bytes, job.to == "format", limit).map_err(Error::new)?;
        return Ok(vec![save(ctx, source, "json", &out)?]);
    }
    let minify = job.option == Some("minify");
    let tabular = matches!(to, "xlsx" | "ods" | "csv" | "tsv" | "html");
    let is_book = BOOKS.contains(&from);

    if !tabular && !is_book {
        let value = data::read(&bytes, from).map_err(Error)?;
        let out = data::write(&value, to, minify).map_err(Error)?;
        // Done only if it opens again.
        data::read(out.as_bytes(), to).map_err(Error)?;
        return Ok(vec![save(ctx, source, to, out.as_bytes())?]);
    }

    let sheets = if is_book {
        sheet::read_book(bytes).map_err(Error)?
    } else if from == "csv" || from == "tsv" {
        let tab = (from == "tsv").then_some('\t');
        vec![sheet::read_csv(&bytes, tab, "").map_err(Error)?]
    } else {
        let value = data::read(&bytes, from).map_err(Error)?;
        vec![data::to_sheet(&value).map_err(Error)?]
    };
    ctx.progress(0.5);

    match to {
        "xlsx" | "ods" => {
            let out = if to == "xlsx" {
                sheet::to_xlsx(&sheets)
            } else {
                sheet::to_ods(&sheets)
            }
            .map_err(Error)?;
            sheet::read_book(out.clone()).map_err(Error)?;
            Ok(vec![save(ctx, source, to, &out)?])
        }
        "csv" | "tsv" => {
            let sep = match to {
                "tsv" => '\t',
                _ => separator(
                    job.option
                        .unwrap_or_else(|| job.settings.text("csv.separator")),
                ),
            };
            let first_only = job.settings.text("sheet.which") == "first";
            let count = if first_only { 1 } else { sheets.len() };
            let mut outputs = Vec::new();
            for one in sheets.iter().take(count) {
                let text = sheet::to_csv(one, sep);
                let encoding = job.settings.text("csv.encoding");
                let out = text::encode(&text, encoding).map_err(Error)?;
                sheet::read_csv(&out, Some(sep), "").map_err(Error)?;
                let named = if count > 1 {
                    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
                    let sheet: String = one
                        .name
                        .chars()
                        .map(|c| {
                            if "<>:\"/\\|?*".contains(c) || c < ' ' {
                                '_'
                            } else {
                                c
                            }
                        })
                        .collect();
                    source.with_file_name(format!("{stem} - {sheet}.{to}"))
                } else {
                    source.to_path_buf()
                };
                outputs.push(save(ctx, &named, to, &out)?);
            }
            Ok(outputs)
        }
        "html" => Ok(vec![save(ctx, source, to, html(&sheets).as_bytes())?]),
        _ => {
            let value = match sheets.as_slice() {
                [one] => data::from_sheet(one),
                many => serde_json::Value::Object(
                    many.iter()
                        .map(|s| (s.name.clone(), data::from_sheet(s)))
                        .collect(),
                ),
            };
            let out = data::write(&value, to, minify).map_err(Error)?;
            data::read(out.as_bytes(), to).map_err(Error)?;
            Ok(vec![save(ctx, source, to, out.as_bytes())?])
        }
    }
}

fn html(sheets: &[sheet::Sheet]) -> String {
    let mut out = String::from(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><style>table{border-collapse:collapse}td{border:1px solid #999;padding:2px 6px}</style></head><body>\n",
    );
    for one in sheets {
        out.push_str(&format!("<h2>{}</h2>\n<table>\n", xml::escape(&one.name)));
        for row in one.strings() {
            out.push_str("<tr>");
            for cell in row {
                out.push_str(&format!("<td>{}</td>", xml::escape(&cell)));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
    }
    out.push_str("</body></html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    #[test]
    fn sheets_and_data_convert_every_way() {
        let csv = b"name,n\nx,2\ny,3\n";
        for to in targets("csv").iter().filter(|t| **t != "csv") {
            let bench = Bench::new(&[("a.csv", csv)]);
            let out = bench.run(to, None).expect(to);
            let kind = Kind::of(&out[0]);
            for back in targets(kind.ext()).iter().filter(|t| **t != kind.ext()) {
                let bytes = std::fs::read(&out[0]).expect("output");
                let again = Bench::new(&[(&format!("b.{}", kind.ext()), &bytes)]);
                // TOML cannot hold a bare list.
                if *back != "toml" {
                    again.run(back, None).expect(back);
                }
            }
        }
    }

    #[test]
    fn only_json_is_offered_format() {
        let ids = |ext| {
            offers(&[Kind::new(ext)], 1)
                .into_iter()
                .map(|o| o.id)
                .collect::<Vec<_>>()
        };
        assert!(ids("json").contains(&"format"));
        for ext in ["xml", "yaml", "toml"] {
            assert!(!ids(ext).contains(&"format"), "{ext}");
        }
    }

    #[test]
    fn a_result_that_does_not_open_again_is_not_announced() {
        // Deeper than the YAML reader takes, though the JSON reader does.
        let deep = [b"[".repeat(110), b"]".repeat(110)].concat();
        let bench = Bench::new(&[("a.json", &deep)]);
        assert!(bench.run("yaml", None).is_err());
        assert_eq!(std::fs::read_dir(&bench.out).unwrap().count(), 0);
    }

    #[test]
    fn broken_inputs_are_refused() {
        for name in ["a.xlsx", "a.xls", "a.json", "a.xml", "a.toml"] {
            let bench = Bench::new(&[(name, b"PK\x03\x04<{[")]);
            assert!(bench.run("csv", None).is_err(), "{name}");
        }
    }
}
