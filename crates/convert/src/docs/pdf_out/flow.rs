//! Lines onto pages: headings stay with what follows, tables repeat their first row and break
//! long cells, sheets that are too wide go on over further pages.

use std::time::{Duration, Instant};

use super::super::doc::{Block, Picture, Span, plain, words};
use super::super::sheet::Sheet;
use super::object::{Pdf, literal, text_string, utf16_hex};
use super::picture;
use super::shape::{Line, Run, Shaper, Style, right_to_left};
use crate::{Ctx, Error};

const MAX_PAGES: usize = 5_000;
const MAX_BLOCKS: usize = 200_000;
const MAX_CELLS: usize = 200_000;
const MAX_COLUMNS: usize = 500;
/// Pixels of all pictures together.
const MAX_ALL_PIXELS: u64 = 600_000_000;
const MAX_TIME: Duration = Duration::from_secs(600);
/// Rows that decide how wide the columns are.
const MEASURED: usize = 200;

const BODY: Style = Style {
    size: 10.5,
    bold: false,
    trailing: false,
};
const PAD: f32 = 3.0;

struct Page {
    size: (f32, f32),
    content: String,
    /// Left, bottom, right, top and the address.
    links: Vec<([f32; 4], String)>,
}

struct Heading {
    level: u8,
    title: String,
    page: usize,
    top: f32,
}

/// A heading line waiting for what follows it.
struct Kept {
    gap: f32,
    line: Line,
    heading: Option<(u8, String)>,
}

type Cells = Vec<Vec<Span>>;

struct Columns {
    widths: Vec<f32>,
    sheet: bool,
}

pub struct Flow<'a> {
    ctx: &'a Ctx<'a>,
    pdf: Pdf,
    shaper: Shaper,
    pages: Vec<Page>,
    headings: Vec<Heading>,
    kept: Vec<Kept>,
    images: Vec<usize>,
    pixels: u64,
    paper: (f32, f32),
    margin: f32,
    /// From the top of the page.
    y: f32,
    done: f32,
    started: Instant,
}

fn fail<E>(_: E) -> Error {
    Error::new(if cfg!(windows) {
        "Windows could not lay out the text"
    } else {
        "The text could not be laid out"
    })
}

impl<'a> Flow<'a> {
    pub fn new(ctx: &'a Ctx<'a>, paper: (f32, f32), margin: f32) -> Result<Flow<'a>, Error> {
        Ok(Flow {
            ctx,
            pdf: Pdf::new(),
            shaper: Shaper::new().map_err(fail)?,
            pages: Vec::new(),
            headings: Vec::new(),
            kept: Vec::new(),
            images: Vec::new(),
            pixels: 0,
            paper,
            margin,
            y: margin,
            done: 0.0,
            started: Instant::now(),
        })
    }

    fn check(&self) -> Result<(), Error> {
        check(self.ctx, self.started)
    }

    fn new_page(&mut self) -> Result<(), Error> {
        self.check()?;
        if self.pages.len() >= MAX_PAGES {
            return Err(Error::new("The document has too many pages"));
        }
        self.ctx.progress(0.1 + 0.85 * self.done);
        self.pages.push(Page {
            size: self.paper,
            content: String::new(),
            links: Vec::new(),
        });
        self.y = self.margin;
        Ok(())
    }

    fn width(&self) -> f32 {
        self.paper.0 - 2.0 * self.margin
    }

    fn bottom(&self) -> f32 {
        self.paper.1 - self.margin
    }

    fn fresh(&self) -> bool {
        self.y <= self.margin
    }

    fn lines(&mut self, spans: &[Span], style: Style, width: f32) -> Result<Vec<Line>, Error> {
        self.check()?;
        let (ctx, started) = (self.ctx, self.started);
        self.shaper
            .lines(spans, style, width, &|| check(ctx, started))
    }

    fn glyphs(&mut self, run: &Run, x: f32, baseline: f32) {
        let height = self.paper.1;
        if let (Some(drawn), Some(text)) = (&run.picture, &run.actual) {
            let image = &drawn.image;
            let id = match image.object.get() {
                Some(id) => id,
                None => {
                    // Only a PDF past its size limit refuses it, and then the whole file fails.
                    let pixels = image.rgba.take();
                    let Ok(id) = picture::rgba(&mut self.pdf, image.w, image.h, &pixels) else {
                        return;
                    };
                    image.object.set(Some(id));
                    self.images.push(id);
                    id
                }
            };
            let page = self.pages.last_mut().expect("a page");
            page.content.push_str(&format!(
                "/Span << /ActualText <FEFF{}> >> BDC\nq {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{id} Do Q\nEMC\n",
                utf16_hex(text),
                drawn.size.0,
                drawn.size.1,
                x + drawn.x,
                height - baseline + drawn.up,
            ));
            return;
        }
        let page = self.pages.last_mut().expect("a page");
        let out = &mut page.content;
        if let Some(text) = &run.actual {
            out.push_str(&format!(
                "/Span << /ActualText <FEFF{}> >> BDC\n",
                utf16_hex(text)
            ));
        }
        out.push_str(&format!("BT /F{} {:.2} Tf", run.font, run.size));
        if run.bold {
            out.push_str(&format!(" 2 Tr {:.3} w", run.size / 30.0));
        }
        let skew = if run.slant { 0.21 } else { 0.0 };
        let font = &self.shaper.fonts.list[run.font];
        // Where the next glyph falls by the font's own width, and the height of the open array.
        let mut next: Option<(f32, f32)> = None;
        for glyph in &run.glyphs {
            let at = x + glyph.x;
            match next {
                Some((pen, up)) if up == glyph.up => {
                    let shift = (pen - at) * 1000.0 / run.size;
                    if shift.abs() >= 0.5 {
                        out.push_str(&format!("{shift:.0}"));
                    }
                }
                _ => {
                    if next.is_some() {
                        out.push_str("] TJ");
                    }
                    out.push_str(&format!(
                        " 1 0 {skew} 1 {at:.2} {:.2} Tm [",
                        height - baseline + glyph.up
                    ));
                }
            }
            out.push_str(&format!("<{:04X}>", glyph.id));
            next = Some((at + font.width(glyph.id) * run.size / 1000.0, glyph.up));
        }
        if next.is_some() {
            out.push_str("] TJ");
        }
        if run.bold {
            out.push_str(" 0 Tr");
        }
        out.push_str(" ET\n");
        if run.actual.is_some() {
            out.push_str("EMC\n");
        }
    }

    /// Draws a line with its top at `top`, without moving down.
    fn draw(&mut self, line: &Line, x: f32, top: f32) {
        let baseline = top + line.baseline;
        for run in &line.runs {
            self.glyphs(run, x, baseline);
        }
        let height = self.paper.1;
        let page = self.pages.last_mut().expect("a page");
        for (left, width, url) in &line.links {
            let left = x + left;
            page.content.push_str(&format!(
                "{left:.2} {:.2} {width:.2} 0.6 re f\n",
                height - baseline - 2.0
            ));
            page.links.push((
                [left, height - top - line.height, left + width, height - top],
                url.clone(),
            ));
        }
    }

    /// Makes room for `need` below what is kept, then draws what is kept.
    fn room(&mut self, need: f32) -> Result<(), Error> {
        let kept: f32 = self.kept.iter().map(|k| k.gap + k.line.height).sum();
        if self.pages.is_empty() || (!self.fresh() && self.y + kept + need > self.bottom()) {
            self.new_page()?;
        }
        for kept in std::mem::take(&mut self.kept) {
            if !self.fresh() {
                self.y += kept.gap;
                if self.y + kept.line.height > self.bottom() {
                    self.new_page()?;
                }
            }
            if let Some((level, title)) = kept.heading {
                self.headings.push(Heading {
                    level,
                    title,
                    page: self.pages.len() - 1,
                    top: self.y,
                });
            }
            self.draw(&kept.line, self.margin, self.y);
            self.y += kept.line.height;
        }
        Ok(())
    }

    fn gap(&mut self, gap: f32) {
        if !self.fresh() {
            self.y += gap;
        }
    }

    /// Lines one below another from `x`.
    fn text(&mut self, lines: &[Line], x: f32, gap: f32) -> Result<(), Error> {
        let first: f32 = lines.iter().take(2).map(|l| l.height).sum();
        self.room(gap + first)?;
        self.gap(gap);
        for line in lines {
            self.room(line.height)?;
            self.draw(line, x, self.y);
            self.y += line.height;
        }
        Ok(())
    }

    fn heading(&mut self, level: u8, spans: &[Span]) -> Result<(), Error> {
        let size = [20.0, 16.0, 13.5, 12.0, 11.0, 10.5][usize::from(level.clamp(1, 6)) - 1];
        let style = Style {
            size,
            bold: true,
            trailing: false,
        };
        // A long run of headings is not kept together.
        let kept: f32 = self.kept.iter().map(|k| k.line.height).sum();
        if kept > (self.bottom() - self.margin) / 2.0 {
            self.room(0.0)?;
        }
        let width = self.width();
        for (i, line) in self.lines(spans, style, width)?.into_iter().enumerate() {
            self.kept.push(Kept {
                gap: if i == 0 { size * 0.7 } else { 0.0 },
                line,
                heading: (i == 0).then(|| (level, words(spans))),
            });
        }
        Ok(())
    }

    fn item(&mut self, level: u8, marker: &str, spans: &[Span]) -> Result<(), Error> {
        let indent = 18.0 * f32::from(level.min(8) + 1);
        let width = (self.width() - indent).max(36.0);
        let rtl = right_to_left(&words(spans));
        let (text_x, marker_x) = if rtl {
            (self.margin, self.margin + width + 3.0)
        } else {
            (self.margin + indent, self.margin + indent - 18.0)
        };
        let style = Style {
            trailing: !rtl,
            ..BODY
        };
        let marker = self.lines(&plain(marker), style, 15.0)?;
        let lines = self.lines(spans, BODY, width)?;
        let Some(first) = lines.first() else {
            return Ok(());
        };
        self.room(3.0 + first.height)?;
        self.gap(3.0);
        if let Some(marker) = marker.first() {
            self.draw(marker, marker_x, self.y);
        }
        for line in &lines {
            self.room(line.height)?;
            self.draw(line, text_x, self.y);
            self.y += line.height;
        }
        Ok(())
    }

    fn picture(&mut self, picture: &Picture) -> Result<(), Error> {
        self.check()?;
        let left = MAX_ALL_PIXELS
            .saturating_sub(self.pixels + self.shaper.drawn())
            .min(self.ctx.limits.pixels);
        let image = picture::image(&mut self.pdf, &picture.bytes, left).map_err(Error)?;
        let Some((id, w, h)) = image else {
            // What cannot be shown is at least named.
            if picture.alt.is_empty() {
                return Ok(());
            }
            let width = self.width();
            let lines = self.lines(&plain(format!("[{}]", picture.alt)), BODY, width)?;
            return self.text(&lines, self.margin, 6.0);
        };
        self.pixels += u64::from(w) * u64::from(h);
        self.images.push(id);
        // 96 pixels to the inch, made smaller to fit the page.
        let (w, h) = (w as f32 * 0.75, h as f32 * 0.75);
        let room = self.bottom() - self.margin;
        let kept: f32 = self.kept.iter().map(|k| k.gap + k.line.height).sum();
        let scale = (self.width() / w)
            .min((room - kept - 6.0).max(room / 2.0) / h)
            .min(1.0);
        let (w, h) = (w * scale, h * scale);
        self.room(6.0 + h)?;
        self.gap(6.0);
        let (x, y) = (self.margin, self.paper.1 - self.y - h);
        let page = self.pages.last_mut().expect("a page");
        page.content.push_str(&format!(
            "q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /Im{id} Do Q\n"
        ));
        self.y += h;
        Ok(())
    }

    /// The narrowest and the natural width of every column.
    fn measure(
        &mut self,
        rows: &[Cells],
        style: Style,
        sheet: bool,
    ) -> Result<Vec<(f32, f32)>, Error> {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns > MAX_COLUMNS || rows.len().saturating_mul(columns) > MAX_CELLS {
            return Err(Error::new("The table is too large for a PDF"));
        }
        let mut widths = vec![(20.0f32, 20.0f32); columns];
        for (n, row) in rows.iter().take(MEASURED).enumerate() {
            // A sheet's first row is bold, and wider for it.
            let style = Style {
                bold: sheet && n == 0,
                ..style
            };
            self.check()?;
            for (i, cell) in row.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
                let (min, max) = self.shaper.widths(cell, style).map_err(fail)?;
                // A little over, so rounding does not wrap the widest cell.
                widths[i].0 = widths[i].0.max(min + 2.0 * PAD + 0.5);
                widths[i].1 = widths[i].1.max(max + 2.0 * PAD + 0.5);
            }
        }
        Ok(widths)
    }

    fn row_lines(
        &mut self,
        row: &Cells,
        columns: &Columns,
        band: &[usize],
        bold: bool,
    ) -> Result<Vec<Vec<Line>>, Error> {
        band.iter()
            .map(|&c| {
                let Some(cell) = row.get(c).filter(|cell| !cell.is_empty()) else {
                    return Ok(Vec::new());
                };
                let style = Style {
                    size: if columns.sheet { 9.0 } else { 9.5 },
                    bold,
                    trailing: columns.sheet && words(cell).trim().parse::<f64>().is_ok(),
                };
                self.lines(cell, style, columns.widths[c] - 2.0 * PAD)
            })
            .collect()
    }

    /// One row, or as much of it as each page holds.
    fn row(
        &mut self,
        cells: &[Vec<Line>],
        columns: &Columns,
        band: &[usize],
        header: Option<&[Vec<Line>]>,
    ) -> Result<(), Error> {
        let height = |lines: &[Line]| lines.iter().map(|l| l.height).sum::<f32>();
        let whole = cells.iter().map(|c| height(c)).fold(12.0, f32::max) + 2.0 * PAD;
        let head = header.map_or(0.0, |h| {
            h.iter().map(|c| height(c)).fold(12.0, f32::max) + 2.0 * PAD
        });
        let next_page = |flow: &mut Self| -> Result<(), Error> {
            flow.new_page()?;
            if let Some(header) = header {
                flow.row(header, columns, band, None)?;
            }
            Ok(())
        };
        // A row that fits a page is not split.
        if !self.fresh()
            && self.y + whole > self.bottom()
            && whole + head <= self.bottom() - self.margin
        {
            next_page(self)?;
        }
        let mut at = vec![0; cells.len()];
        let mut untouched = false;
        loop {
            let room = self.bottom() - self.y - 2.0 * PAD;
            let mut take: Vec<usize> = cells
                .iter()
                .zip(&at)
                .map(|(cell, &from)| {
                    let mut used = 0.0;
                    cell[from..]
                        .iter()
                        .take_while(|l| {
                            used += l.height;
                            used <= room
                        })
                        .count()
                })
                .collect();
            let left = cells.iter().zip(&at).any(|(c, &from)| from < c.len());
            let nothing = take.iter().all(|&n| n == 0);
            if nothing && (left || room < 12.0) && !self.fresh() && !untouched {
                next_page(self)?;
                untouched = true;
                continue;
            }
            if nothing && left {
                // A line taller than a page: taken all the same, one at a time.
                for (n, (cell, &from)) in take.iter_mut().zip(cells.iter().zip(&at)) {
                    *n = usize::from(from < cell.len());
                }
            }
            let slice = cells
                .iter()
                .zip(at.iter().zip(&take))
                .map(|(c, (&from, &n))| height(&c[from..from + n]))
                .fold(12.0, f32::max)
                + 2.0 * PAD;
            let mut x = self.margin;
            for (i, &c) in band.iter().enumerate() {
                let width = columns.widths[c];
                let y = self.paper.1 - self.y - slice;
                let page = self.pages.last_mut().expect("a page");
                page.content.push_str(&format!(
                    "0.6 G 0.5 w {x:.2} {y:.2} {width:.2} {slice:.2} re S 0 G\n"
                ));
                let mut top = self.y + PAD;
                for line in &cells[i][at[i]..at[i] + take[i]] {
                    self.draw(line, x + PAD, top);
                    top += line.height;
                }
                x += width;
            }
            self.y += slice;
            for (from, n) in at.iter_mut().zip(&take) {
                *from += n;
            }
            if cells.iter().zip(&at).all(|(c, &from)| from >= c.len()) {
                return Ok(());
            }
            next_page(self)?;
            untouched = true;
        }
    }

    /// Columns that do not fit beside each other go to further pages, all rows each time.
    fn table(&mut self, rows: &[Cells], columns: &Columns) -> Result<(), Error> {
        let mut bands: Vec<Vec<usize>> = Vec::new();
        let mut used = f32::MAX;
        for (i, &width) in columns.widths.iter().enumerate() {
            if used + width > self.width() + 0.5 {
                bands.push(Vec::new());
                used = 0.0;
            }
            bands.last_mut().expect("a band").push(i);
            used += width;
        }
        for (n, band) in bands.iter().enumerate() {
            let Some(first) = rows.first() else {
                break;
            };
            let head = self.row_lines(first, columns, band, columns.sheet)?;
            let tall: f32 = head
                .iter()
                .map(|c| c.iter().map(|l| l.height).sum::<f32>())
                .fold(12.0, f32::max);
            // A further band starts its own page; the first needs room for one more row.
            if n == 0 {
                self.room(6.0 + 2.0 * (tall + 2.0 * PAD))?;
                self.gap(6.0);
            } else {
                self.new_page()?;
            }
            self.row(&head, columns, band, None)?;
            // A first row that fills half a page is not repeated.
            let repeat = tall <= (self.bottom() - self.margin) / 2.0;
            for row in rows.iter().skip(1) {
                let cells = self.row_lines(row, columns, band, false)?;
                self.row(&cells, columns, band, repeat.then_some(head.as_slice()))?;
            }
        }
        Ok(())
    }

    fn document_table(&mut self, rows: &[Cells]) -> Result<(), Error> {
        let measured = self.measure(rows, Style { size: 9.5, ..BODY }, false)?;
        let width = self.width();
        let narrow: f32 = measured.iter().map(|w| w.0).sum();
        let natural: f32 = measured.iter().map(|w| w.1).sum();
        let widths = measured
            .iter()
            .map(|&(min, max)| {
                if natural <= width {
                    max
                } else if narrow <= width {
                    min + (max - min) * (width - narrow) / (natural - narrow)
                } else {
                    min.min(width)
                }
            })
            .collect();
        self.table(
            rows,
            &Columns {
                widths,
                sheet: false,
            },
        )
    }

    pub fn document(&mut self, blocks: &[Block]) -> Result<(), Error> {
        if blocks.len() > MAX_BLOCKS {
            return Err(Error::new("The document is too large for a PDF"));
        }
        // The number each level of an ordered list is at.
        let mut counts = [0u32; 9];
        for (i, block) in blocks.iter().enumerate() {
            self.check()?;
            self.done = i as f32 / blocks.len() as f32;
            if !matches!(block, Block::Item { .. }) {
                counts = [0; 9];
            }
            match block {
                Block::Heading(level, spans) => self.heading(*level, spans)?,
                Block::Para(spans) => {
                    let width = self.width();
                    let lines = self.lines(spans, BODY, width)?;
                    self.text(&lines, self.margin, 6.0)?;
                }
                Block::Item {
                    level,
                    ordered,
                    spans,
                } => {
                    let at = usize::from((*level).min(8));
                    counts[at + 1..].fill(0);
                    // A bulleted item ends the numbering of its level.
                    counts[at] = if *ordered { counts[at] + 1 } else { 0 };
                    let marker = if *ordered {
                        number(counts[at], at)
                    } else {
                        ["\u{2022}", "\u{25e6}", "\u{25aa}"][at % 3].to_string()
                    };
                    self.item(*level, &marker, spans)?;
                }
                Block::Table(rows) => self.document_table(rows)?,
                Block::Picture(picture) => self.picture(picture)?,
                Block::PageBreak => {
                    self.room(0.0)?;
                    self.new_page()?;
                }
            }
        }
        Ok(())
    }

    /// Every sheet starts a page under its name, on its side when it is wide.
    pub fn sheets(&mut self, sheets: &[Sheet]) -> Result<(), Error> {
        let upright = self.paper;
        for (i, sheet) in sheets.iter().enumerate() {
            self.done = i as f32 / sheets.len() as f32;
            let rows: Vec<Cells> = sheet
                .rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|c| {
                            let text = c.show();
                            if text.is_empty() {
                                Vec::new()
                            } else {
                                plain(text)
                            }
                        })
                        .collect()
                })
                .collect();
            let measured = self.measure(&rows, Style { size: 9.0, ..BODY }, true)?;
            self.paper = upright;
            let natural: f32 = measured.iter().map(|w| w.1.min(220.0)).sum();
            if natural > self.width() {
                self.paper = (upright.1.max(upright.0), upright.1.min(upright.0));
            }
            let limit = self.width().min(220.0);
            let widths = measured.iter().map(|w| w.1.min(limit)).collect();
            self.new_page()?;
            self.heading(2, &plain(sheet.name.as_str()))?;
            self.table(
                &rows,
                &Columns {
                    widths,
                    sheet: true,
                },
            )?;
            self.room(0.0)?;
        }
        Ok(())
    }

    /// The whole file and its number of pages.
    pub fn finish(mut self, title: &str) -> Result<(Vec<u8>, u32), Error> {
        self.room(0.0)?;
        self.check()?;
        let mut pdf = self.pdf;
        let (root, info, tree, resources) = (pdf.id(), pdf.id(), pdf.id(), pdf.id());
        let fonts: Vec<usize> = self.shaper.fonts.list.iter().map(|_| pdf.id()).collect();
        self.shaper.fonts.write(&mut pdf, &fonts).map_err(Error)?;
        let fonts: String = fonts
            .iter()
            .enumerate()
            .map(|(i, id)| format!("/F{i} {id} 0 R "))
            .collect();
        let images: String = self
            .images
            .iter()
            .map(|id| format!("/Im{id} {id} 0 R "))
            .collect();
        pdf.object(
            resources,
            &format!("<< /Font << {fonts}>> /XObject << {images}>> >>"),
        )
        .map_err(Error)?;

        let ids: Vec<usize> = self.pages.iter().map(|_| pdf.id()).collect();
        for (page, &id) in self.pages.iter().zip(&ids) {
            let content = pdf.id();
            pdf.stream(content, "", page.content.as_bytes())
                .map_err(Error)?;
            let mut links = String::new();
            for ([l, b, r, t], url) in &page.links {
                let link = pdf.id();
                pdf.object(
                    link,
                    &format!(
                        "<< /Type /Annot /Subtype /Link /Rect [{l:.2} {b:.2} {r:.2} {t:.2}] /Border [0 0 0] /A << /S /URI /URI {} >> >>",
                        literal(url)
                    ),
                )
                .map_err(Error)?;
                links.push_str(&format!("{link} 0 R "));
            }
            let (w, h) = page.size;
            pdf.object(
                id,
                &format!(
                    "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Resources {resources} 0 R /Contents {content} 0 R /Annots [{links}] >>"
                ),
            )
            .map_err(Error)?;
        }
        let kids: String = ids.iter().map(|id| format!("{id} 0 R ")).collect();
        pdf.object(
            tree,
            &format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", ids.len()),
        )
        .map_err(Error)?;
        let outlines = bookmarks(&mut pdf, &self.headings, &self.pages, &ids).map_err(Error)?;
        pdf.object(
            root,
            &format!("<< /Type /Catalog /Pages {tree} 0 R {outlines}>>"),
        )
        .map_err(Error)?;
        pdf.object(info, &format!("<< /Title {} >>", text_string(title)))
            .map_err(Error)?;
        Ok((pdf.finish(root, info), ids.len() as u32))
    }
}

fn check(ctx: &Ctx, started: Instant) -> Result<(), Error> {
    if ctx.cancelled() {
        Err(Error::new("Conversion cancelled"))
    } else if started.elapsed() > MAX_TIME {
        Err(Error::new("The conversion took too long"))
    } else {
        Ok(())
    }
}

/// The marker of an ordered list: 1. then a. then i. by level.
fn number(n: u32, level: usize) -> String {
    match level % 3 {
        1 => {
            let letter = char::from(b'a' + ((n - 1) % 26) as u8);
            format!("{letter}.")
        }
        2 if n < 40 => {
            let tens = "x".repeat((n / 10) as usize);
            let ones = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix"];
            format!("{tens}{}.", ones[(n % 10) as usize])
        }
        _ => format!("{n}."),
    }
}

/// The headings as a tree of bookmarks; the entry of the catalog that names it.
fn bookmarks(
    pdf: &mut Pdf,
    headings: &[Heading],
    pages: &[Page],
    ids: &[usize],
) -> Result<String, String> {
    if headings.is_empty() {
        return Ok(String::new());
    }
    let outlines = pdf.id();
    let objects: Vec<usize> = headings.iter().map(|_| pdf.id()).collect();
    // The last entry of the list is the top; `open` holds the path to the one before.
    let top = headings.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); top + 1];
    let mut parent = vec![top; top];
    let mut open: Vec<usize> = Vec::new();
    for (i, heading) in headings.iter().enumerate() {
        while open
            .last()
            .is_some_and(|&o| headings[o].level >= heading.level)
        {
            open.pop();
        }
        parent[i] = open.last().copied().unwrap_or(top);
        children[parent[i]].push(i);
        open.push(i);
    }
    let ends = |list: &[usize]| {
        list.first()
            .zip(list.last())
            .map_or_else(String::new, |(&a, &b)| {
                format!("/First {} 0 R /Last {} 0 R ", objects[a], objects[b])
            })
    };
    for (i, heading) in headings.iter().enumerate() {
        let siblings = &children[parent[i]];
        let at = siblings
            .binary_search(&i)
            .map_err(|_| "a bookmark is lost")?;
        let mut links = String::new();
        if at > 0 {
            links.push_str(&format!("/Prev {} 0 R ", objects[siblings[at - 1]]));
        }
        if let Some(&next) = siblings.get(at + 1) {
            links.push_str(&format!("/Next {} 0 R ", objects[next]));
        }
        if !children[i].is_empty() {
            links.push_str(&ends(&children[i]));
            links.push_str(&format!("/Count -{} ", children[i].len()));
        }
        let above = objects.get(parent[i]).copied().unwrap_or(outlines);
        pdf.object(
            objects[i],
            &format!(
                "<< /Title {} /Parent {above} 0 R {links}/Dest [{} 0 R /XYZ 0 {:.2} 0] >>",
                text_string(&heading.title),
                ids[heading.page],
                pages[heading.page].size.1 - heading.top,
            ),
        )?;
    }
    pdf.object(
        outlines,
        &format!(
            "<< /Type /Outlines {}/Count {} >>",
            ends(&children[top]),
            children[top].len()
        ),
    )?;
    Ok(format!("/Outlines {outlines} 0 R "))
}
