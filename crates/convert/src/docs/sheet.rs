//! Workbooks: one model, read from and written to every sheet format.

use std::io::{Cursor, Read};

use calamine::{Data, ExcelDateTime, ExcelDateTimeType, Ods, Reader, Xls, Xlsb, Xlsx};
use quick_xml::events::Event;

use super::{csv, pack, text, xml};

const MAX_CELLS: usize = 4_000_000;
/// Cells repeat shared strings, so the text of all of them together is bounded too.
const MAX_TEXT: usize = 256 << 20;
const TOO_LARGE: &str = "the workbook is too large";
const DAMAGED: &str = "the workbook is damaged or protected";
/// What a sheet of XLSX holds.
const XLSX_ROWS: usize = 1_048_576;
const XLSX_COLUMNS: usize = 16_384;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
}

impl Cell {
    pub fn show(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(t) => t.clone(),
            Cell::Number(n) => n.to_string(),
            Cell::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
}

impl Sheet {
    pub fn strings(&self) -> Vec<Vec<String>> {
        self.rows
            .iter()
            .map(|r| r.iter().map(Cell::show).collect())
            .collect()
    }
}

/// Days since 1899-12-30, as spreadsheets count them, to `YYYY-MM-DD[ hh:mm:ss]`.
fn date(serial: f64) -> String {
    let seconds = (serial * 86_400.0).round() as i64;
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let clock = format!("{:02}:{:02}:{:02}", time / 3600, time / 60 % 60, time % 60);
    if days == 0 {
        return clock;
    }
    // Howard Hinnant's days-from-civil, run backwards. 25569 days lie between 1899-12-30 and 1970.
    let z = days - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let date = format!("{year:04}-{month:02}-{day:02}");
    if time == 0 {
        date
    } else {
        format!("{date} {clock}")
    }
}

/// A date of either epoch as text, a length of time as hours, minutes and seconds.
fn moment(d: &ExcelDateTime) -> String {
    let serial = d.as_f64();
    if d.is_duration() {
        return duration((serial * 86_400.0).round() as i64);
    }
    let as_1900 = ExcelDateTime::new(serial, ExcelDateTimeType::DateTime, false);
    // The 1904 epoch lies 1462 days later; a time of day alone has no epoch.
    if serial >= 1.0 && d.to_ymd_hms_milli() != as_1900.to_ymd_hms_milli() {
        date(serial + 1462.0)
    } else {
        date(serial)
    }
}

fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let s = seconds.unsigned_abs();
    format!("{sign}{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// ODS writes a length of time as `PT36H00M00S`.
fn iso_duration(text: &str) -> Option<String> {
    let mut rest = text.strip_prefix('P')?;
    let (mut total, mut in_time) = (0.0, false);
    while let Some(first) = rest.chars().next() {
        if first == 'T' {
            in_time = true;
            rest = &rest[1..];
            continue;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let number: f64 = rest[..end].parse().ok()?;
        total += number
            * match (rest[end..].chars().next()?, in_time) {
                ('D', false) => 86_400.0,
                ('H', true) => 3600.0,
                ('M', true) => 60.0,
                ('S', true) => 1.0,
                _ => return None,
            };
        rest = &rest[end + 1..];
    }
    Some(duration(total.round() as i64))
}

fn cell(data: &Data) -> Cell {
    match data {
        Data::Empty => Cell::Empty,
        Data::Int(n) => Cell::Number(*n as f64),
        Data::Float(n) => Cell::Number(*n),
        Data::Bool(b) => Cell::Bool(*b),
        Data::DateTime(d) => Cell::Text(moment(d)),
        Data::DurationIso(s) => Cell::Text(iso_duration(s).unwrap_or_else(|| s.clone())),
        Data::String(s) | Data::DateTimeIso(s) => Cell::Text(s.clone()),
        other => Cell::Text(other.to_string()),
    }
}

/// The rectangle from A1 to the last cell, checked before anything of its size is made.
#[derive(Default)]
struct Grid {
    cells: Vec<(u32, u32, Cell)>,
    height: usize,
    width: usize,
    text: usize,
}

impl Grid {
    /// `used` counts the cells of the sheets before this one.
    fn put(&mut self, at: (u32, u32), value: Cell, used: usize) -> Result<(), String> {
        if let Cell::Text(t) = &value {
            self.text += t.len();
        }
        self.height = self.height.max(at.0 as usize + 1);
        self.width = self.width.max(at.1 as usize + 1);
        if self.text > MAX_TEXT
            || self.cells.len() >= MAX_CELLS
            || self.height.saturating_mul(self.width).saturating_add(used) > MAX_CELLS
        {
            return Err(TOO_LARGE.into());
        }
        self.cells.push((at.0, at.1, value));
        Ok(())
    }

    fn rows(self) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![Cell::Empty; self.width]; self.height];
        for (r, c, value) in self.cells {
            rows[r as usize][c as usize] = value;
        }
        rows
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Xlsx,
    Xlsb,
    Ods,
    Xls,
}

/// Told by the content.
fn format(bytes: &[u8]) -> Result<Format, String> {
    if !bytes.starts_with(b"PK") {
        return Ok(Format::Xls);
    }
    // Unpack every part once under the limit before a reader does it without one.
    let mut package = pack::Pack::open(bytes.to_vec())?;
    let names = package.names();
    for name in &names {
        package.read(name)?;
    }
    let has = |wanted| names.iter().any(|n| n == wanted);
    Ok(if has("xl/workbook.bin") {
        Format::Xlsb
    } else if has("content.xml") {
        Format::Ods
    } else {
        Format::Xlsx
    })
}

fn attr(e: &quick_xml::events::BytesStart, name: &str) -> Option<String> {
    let found = e.attributes().flatten().find(|a| a.key.as_ref() == name)?;
    Some(found.value.into_owned())
}

/// `calamine` builds an ODS sheet whole while it opens the file, so its size is worked out from
/// the XML first. True if a cell holds a formula.
fn scan_ods(bytes: &[u8]) -> Result<bool, String> {
    let content = pack::Pack::open(bytes.to_vec())?.read("content.xml")?;
    let mut reader = quick_xml::Reader::from_reader(content.as_slice());
    let mut buffer = Vec::new();
    let repeat = |e: &quick_xml::events::BytesStart, name| {
        attr(e, name)
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1)
    };
    let mut formulas = false;
    let mut total = 0_usize;
    // Of the sheet being read: rows passed, first and last with content, the widest.
    let (mut row, mut first, mut last, mut width) = (0_usize, None, 0, 0);
    // Of the row being read: columns passed, the last with content, how often it stands.
    let (mut column, mut used, mut times) = (0_usize, 0, 1);
    loop {
        let event = reader.read_event_into(&mut buffer).map_err(|_| DAMAGED)?;
        let (start, empty) = match &event {
            Event::Start(e) => (Some(e), false),
            Event::Empty(e) => (Some(e), true),
            _ => (None, false),
        };
        let mut row_ends =
            matches!(&event, Event::End(e) if e.name().as_ref() == "table:table-row");
        if let Some(e) = start {
            match e.name().as_ref() {
                "table:table" => (row, first, last, width) = (0, None, 0, 0),
                "table:table-row" => {
                    (column, used, times) = (0, 0, repeat(e, "table:number-rows-repeated"));
                    row_ends = empty;
                }
                "table:table-cell" | "table:covered-table-cell" => {
                    let formula = attr(e, "table:formula").is_some();
                    formulas |= formula;
                    column = column
                        .saturating_add(repeat(e, "table:number-columns-repeated"))
                        .min(XLSX_COLUMNS);
                    if formula || attr(e, "office:value-type").is_some() {
                        used = column;
                    }
                }
                _ => {}
            }
        }
        if row_ends {
            let end = row.saturating_add(times).min(XLSX_ROWS);
            if used > 0 {
                first.get_or_insert(row);
                last = end;
                width = width.max(used);
                // What is made for the row element itself.
                total = total.saturating_add(used);
            }
            row = end;
        }
        match &event {
            Event::End(e) if e.name().as_ref() == "table:table" => {
                let height = first.map_or(0, |f| last - f);
                total = total.saturating_add(height.saturating_mul(width));
            }
            Event::Eof => return Ok(formulas),
            _ => {}
        }
        if total > MAX_CELLS {
            return Err(TOO_LARGE.into());
        }
        buffer.clear();
    }
}

/// The records of a BIFF substream from `at` to its end: their type and data.
fn substream(stream: &[u8], at: usize) -> impl Iterator<Item = (u16, &[u8])> {
    let mut rest = stream.get(at..).unwrap_or_default();
    let mut depth = 0_i32;
    std::iter::from_fn(move || {
        let head = rest.get(..4)?;
        let kind = u16::from_le_bytes([head[0], head[1]]);
        let length = usize::from(u16::from_le_bytes([head[2], head[3]]));
        let data = rest.get(4..4 + length)?;
        rest = &rest[4 + length..];
        match kind {
            0x0809 => depth += 1,
            0x000A => {
                depth -= 1;
                if depth <= 0 {
                    rest = &[];
                }
            }
            _ => {}
        }
        Some((kind, data))
    })
}

/// `calamine` reads every sheet of an XLS file while it opens it, so the cells are measured from
/// the records first. True if a cell holds a formula.
fn scan_xls(bytes: &[u8]) -> Result<bool, String> {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| DAMAGED)?;
    let mut stream = Vec::new();
    file.open_stream("/Workbook")
        .or_else(|_| file.open_stream("/Book"))
        .map_err(|_| DAMAGED)?
        .take(bytes.len() as u64)
        .read_to_end(&mut stream)
        .map_err(|_| DAMAGED)?;
    let word = |d: &[u8], at: usize| {
        d.get(at..at + 2)
            .map_or(0, |w| u32::from(u16::from_le_bytes([w[0], w[1]])))
    };
    let mut formulas = false;
    let (mut total, mut seen) = (0_usize, 0_usize);
    // 0x0085 names a sheet and where its records start.
    for (kind, data) in substream(&stream, 0) {
        let Some(at) = data.get(..4).filter(|_| kind == 0x0085) else {
            continue;
        };
        let at = u32::from_le_bytes([at[0], at[1], at[2], at[3]]) as usize;
        let mut rows: Option<(u32, u32)> = None;
        let mut columns = (u32::MAX, 0);
        for (kind, data) in substream(&stream, at) {
            seen += 1;
            // Many sheets may point at the same records.
            if seen > 10_000_000 {
                return Err(TOO_LARGE.into());
            }
            let last = match kind {
                0x0006 | 0x0203 | 0x0204 | 0x00D6 | 0x0205 | 0x027E | 0x00FD => word(data, 2),
                0x00BD => word(data, data.len().saturating_sub(2)),
                _ => continue,
            };
            formulas |= kind == 0x0006;
            let (row, column) = (word(data, 0), word(data, 2));
            rows = Some(rows.map_or((row, row), |r| (r.0.min(row), r.1.max(row))));
            columns = (columns.0.min(column), columns.1.max(column).max(last));
        }
        if let Some((top, bottom)) = rows {
            let height = (bottom - top) as usize + 1;
            let width = columns.1.saturating_sub(columns.0) as usize + 1;
            total = total.saturating_add(height.saturating_mul(width));
            if total > MAX_CELLS {
                return Err(TOO_LARGE.into());
            }
        }
    }
    Ok(formulas)
}

/// True if the workbook holds formulas, whose results are all that is taken from it.
pub fn has_formulas(bytes: &[u8]) -> Result<bool, String> {
    match format(bytes)? {
        Format::Ods => scan_ods(bytes),
        Format::Xls => scan_xls(bytes),
        Format::Xlsx => {
            let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|_| DAMAGED)?;
            for name in book.sheet_names() {
                let mut reader = book.worksheet_cells_reader(&name).map_err(|_| DAMAGED)?;
                while let Some(found) = reader.next_formula().map_err(|_| DAMAGED)? {
                    if !found.get_value().is_empty() {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        }
        Format::Xlsb => {
            let mut book = Xlsb::new(Cursor::new(bytes)).map_err(|_| DAMAGED)?;
            for name in book.sheet_names() {
                let mut reader = book.worksheet_cells_reader(&name).map_err(|_| DAMAGED)?;
                while let Some(found) = reader.next_formula().map_err(|_| DAMAGED)? {
                    if !found.get_value().is_empty() {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        }
    }
}

/// The sheets of a book whose size `calamine` itself already holds.
fn ranges(mut book: impl Reader<Cursor<Vec<u8>>>) -> Result<Vec<Sheet>, String> {
    let mut sheets = Vec::new();
    let mut used = 0;
    for name in book.sheet_names() {
        let range = book.worksheet_range(&name).map_err(|_| DAMAGED)?;
        let (top, left) = range.start().unwrap_or((0, 0));
        let mut grid = Grid::default();
        for (r, c, data) in range.used_cells() {
            grid.put((top + r as u32, left + c as u32), cell(data), used)?;
        }
        used += grid.height * grid.width;
        sheets.push(Sheet {
            name,
            rows: grid.rows(),
        });
    }
    Ok(sheets)
}

/// XLSX, XLSM, XLS, XLSB and ODS. The format is read from the content.
pub fn read_book(bytes: Vec<u8>) -> Result<Vec<Sheet>, String> {
    let kind = format(&bytes)?;
    // XLSX and XLSB are read cell by cell, so nothing is made of a size the file only claims.
    macro_rules! stream {
        ($book:ty) => {{
            let mut book = <$book>::new(Cursor::new(bytes)).map_err(|_| DAMAGED)?;
            let mut sheets = Vec::new();
            let mut used = 0;
            for name in book.sheet_names() {
                let mut grid = Grid::default();
                let mut reader = book.worksheet_cells_reader(&name).map_err(|_| DAMAGED)?;
                while let Some(found) = reader.next_cell().map_err(|_| DAMAGED)? {
                    let data = Data::from(found.get_value().clone());
                    if data != Data::Empty {
                        grid.put(found.get_position(), cell(&data), used)?;
                    }
                }
                used += grid.height * grid.width;
                sheets.push(Sheet {
                    name,
                    rows: grid.rows(),
                });
            }
            Ok(sheets)
        }};
    }
    match kind {
        Format::Xlsx => stream!(Xlsx<Cursor<Vec<u8>>>),
        Format::Xlsb => stream!(Xlsb<Cursor<Vec<u8>>>),
        Format::Ods => {
            scan_ods(&bytes)?;
            ranges(Ods::new(Cursor::new(bytes)).map_err(|_| DAMAGED)?)
        }
        Format::Xls => {
            scan_xls(&bytes)?;
            ranges(Xls::new(Cursor::new(bytes)).map_err(|_| DAMAGED)?)
        }
    }
}

/// A number only if writing it again gives the same letters, so `007` and `+1` stay text.
fn guess(cell: String) -> Cell {
    if cell.is_empty() {
        return Cell::Empty;
    }
    match cell.parse::<f64>() {
        Ok(n) if n.is_finite() && n.to_string() == cell && cell.len() <= 15 => Cell::Number(n),
        _ => Cell::Text(cell),
    }
}

pub fn read_csv(bytes: &[u8], sep: Option<char>, encoding: &str) -> Result<Sheet, String> {
    let text = text::decode_as(bytes, encoding);
    let sep = sep.unwrap_or_else(|| csv::detect(&text));
    let rows = csv::parse(&text, sep)?
        .into_iter()
        .map(|r| r.into_iter().map(guess).collect())
        .collect();
    Ok(Sheet {
        name: "Sheet1".into(),
        rows,
    })
}

/// Text that a spreadsheet would run as a formula when it opens a CSV gets a quote mark.
fn inert(cell: &Cell) -> String {
    match cell {
        Cell::Text(t) if t.starts_with(['=', '+', '-', '@', '\t', '\r']) => format!("'{t}"),
        c => c.show(),
    }
}

pub fn to_csv(sheet: &Sheet, sep: char) -> String {
    let rows: Vec<Vec<String>> = sheet
        .rows
        .iter()
        .map(|r| r.iter().map(inert).collect())
        .collect();
    csv::write(&rows, sep)
}

/// Excel forbids these letters in sheet names and allows 31 of them.
fn sheet_names(sheets: &[Sheet]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (i, sheet) in sheets.iter().enumerate() {
        let clean: String = sheet
            .name
            .chars()
            .filter(|c| !"[]:*?/\\".contains(*c))
            .take(28)
            .collect();
        let taken = names.iter().any(|n| n.eq_ignore_ascii_case(&clean));
        names.push(if clean.is_empty() || taken {
            format!("Sheet{}", i + 1)
        } else {
            clean
        });
    }
    names
}

pub fn column(mut i: usize) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    name.reverse();
    String::from_utf8_lossy(&name).into_owned()
}

/// Text goes in as an inline string, never as a formula.
pub fn to_xlsx(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
    let too_big =
        |s: &Sheet| s.rows.len() > XLSX_ROWS || s.rows.iter().any(|r| r.len() > XLSX_COLUMNS);
    if sheets.iter().any(too_big) {
        return Err(
            "the table is larger than XLSX can hold (1,048,576 rows, 16,384 columns)".into(),
        );
    }
    let names = sheet_names(sheets);
    let mut types = format!(
        "{HEAD}<Types xmlns=\"{PKG}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>"
    );
    let mut book = format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets>");
    let mut rels = format!("{HEAD}<Relationships xmlns=\"{PKG}/relationships\">");
    let mut parts = Vec::new();
    for (i, (sheet, name)) in sheets.iter().zip(&names).enumerate() {
        let n = i + 1;
        types.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"));
        book.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            xml::escape(name)
        ));
        rels.push_str(&format!("<Relationship Id=\"rId{n}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"));
        let mut body = format!("{HEAD}<worksheet xmlns=\"{MAIN}\"><sheetData>");
        for (r, row) in sheet.rows.iter().enumerate() {
            body.push_str(&format!("<row r=\"{}\">", r + 1));
            for (c, cell) in row.iter().enumerate() {
                let at = format!("{}{}", column(c), r + 1);
                match cell {
                    Cell::Empty => {}
                    Cell::Number(v) => body.push_str(&format!("<c r=\"{at}\"><v>{v}</v></c>")),
                    Cell::Bool(b) => body.push_str(&format!(
                        "<c r=\"{at}\" t=\"b\"><v>{}</v></c>",
                        u8::from(*b)
                    )),
                    Cell::Text(t) => body.push_str(&format!(
                        "<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                        xml::escape(t)
                    )),
                }
            }
            body.push_str("</row>");
        }
        body.push_str("</sheetData></worksheet>");
        parts.push((format!("xl/worksheets/sheet{n}.xml"), body));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    rels.push_str("</Relationships>");
    let root = format!(
        "{HEAD}<Relationships xmlns=\"{PKG}/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    parts.push(("[Content_Types].xml".into(), types));
    parts.push(("_rels/.rels".into(), root));
    parts.push(("xl/workbook.xml".into(), book));
    parts.push(("xl/_rels/workbook.xml.rels".into(), rels));
    let parts: Vec<(&str, &[u8])> = parts
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_bytes()))
        .collect();
    pack::pack(&parts)
}

pub fn to_ods(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    const MIME: &str = "application/vnd.oasis.opendocument.spreadsheet";
    let mut body = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" office:version=\"1.2\"><office:body><office:spreadsheet>",
    );
    for (sheet, name) in sheets.iter().zip(sheet_names(sheets)) {
        body.push_str(&format!(
            "<table:table table:name=\"{}\">",
            xml::escape(&name)
        ));
        for row in &sheet.rows {
            body.push_str("<table:table-row>");
            for cell in row {
                let attrs = match cell {
                    Cell::Empty => {
                        body.push_str("<table:table-cell/>");
                        continue;
                    }
                    Cell::Text(_) => "office:value-type=\"string\"".to_string(),
                    Cell::Number(n) => {
                        format!("office:value-type=\"float\" office:value=\"{n}\"")
                    }
                    Cell::Bool(b) => {
                        format!("office:value-type=\"boolean\" office:boolean-value=\"{b}\"")
                    }
                };
                body.push_str(&format!(
                    "<table:table-cell {attrs}><text:p>{}</text:p></table:table-cell>",
                    xml::escape(&cell.show())
                ));
            }
            body.push_str("</table:table-row>");
        }
        body.push_str("</table:table>");
    }
    body.push_str("</office:spreadsheet></office:body></office:document-content>");
    let manifest = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{MIME}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>"
    );
    pack::pack(&[
        ("mimetype", MIME.as_bytes()),
        ("content.xml", body.as_bytes()),
        ("META-INF/manifest.xml", manifest.as_bytes()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Sheet> {
        let csv = "name,qty,ok\nÄpfel,2.5,007\n=1+1,-3,\n";
        vec![read_csv(csv.as_bytes(), None, "utf8").unwrap()]
    }

    #[test]
    fn xlsx_and_ods_reopen_with_the_same_cells() {
        let sheets = sample();
        assert_eq!(read_book(to_xlsx(&sheets).unwrap()).unwrap(), sheets);
        assert_eq!(read_book(to_ods(&sheets).unwrap()).unwrap(), sheets);
    }

    #[test]
    fn formulas_stay_text_and_numbers_stay_exact() {
        let sheet = &sample()[0];
        assert_eq!(sheet.rows[1][2], Cell::Text("007".into()));
        assert!(to_csv(sheet, ',').contains("'=1+1,-3"));
        assert_eq!(date(45_000.5), "2023-03-15 12:00:00");
        assert_eq!(column(27), "AB");
    }

    const ROOT: &[u8] = b"<Relationships><Relationship Id=\"r\" Type=\"x/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";

    #[test]
    fn a_1904_book_and_long_durations_read_right() {
        let style = "<styleSheet><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"[h]:mm:ss\"/></numFmts><cellXfs count=\"3\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/></cellXfs></styleSheet>";
        let book = |props: &str| {
            pack::pack(&[
                ("[Content_Types].xml", b"<Types/>".as_slice()),
                ("_rels/.rels", ROOT),
                ("xl/workbook.xml", format!("<workbook xmlns:r=\"r\">{props}<sheets><sheet name=\"a\" sheetId=\"1\" r:id=\"r1\"/></sheets></workbook>").as_bytes()),
                ("xl/_rels/workbook.xml.rels", b"<Relationships><Relationship Id=\"r1\" Type=\"x/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"),
                ("xl/styles.xml", style.as_bytes()),
                ("xl/worksheets/sheet1.xml", b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>1</v></c><c r=\"B1\" s=\"2\"><v>1.5</v></c><c r=\"C1\"><f>1+1</f><v>2</v></c></row></sheetData></worksheet>"),
            ])
            .unwrap()
        };
        let row = |bytes| read_book(bytes).unwrap()[0].strings()[0].clone();
        assert_eq!(row(book("")), ["1899-12-31", "36:00:00", "2"]);
        let late = book("<workbookPr date1904=\"1\"/>");
        assert_eq!(row(late.clone()), ["1904-01-02", "36:00:00", "2"]);
        assert!(has_formulas(&late).unwrap());
        assert!(!has_formulas(&to_xlsx(&sample()).unwrap()).unwrap());
        assert_eq!(iso_duration("PT36H00M00S").as_deref(), Some("36:00:00"));
    }

    #[test]
    fn sizes_are_checked_before_anything_is_made() {
        let xlsx = pack::pack(&[
            ("_rels/.rels", ROOT),
            ("xl/workbook.xml", b"<workbook xmlns:r=\"r\"><sheets><sheet name=\"a\" sheetId=\"1\" r:id=\"r1\"/></sheets></workbook>".as_slice()),
            ("xl/_rels/workbook.xml.rels", b"<Relationships><Relationship Id=\"r1\" Type=\"x/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"),
            ("xl/worksheets/sheet1.xml", b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"1048576\"><c r=\"XFD1048576\"><v>1</v></c></row></sheetData></worksheet>"),
        ])
        .unwrap();
        assert_eq!(read_book(xlsx), Err(TOO_LARGE.into()));
        let ods = pack::pack(&[(
            "content.xml",
            b"<office:document-content><table:table><table:table-row table:number-rows-repeated=\"1000000\"><table:table-cell office:value-type=\"float\" office:value=\"1\" table:number-columns-repeated=\"16000\"/></table:table-row></table:table></office:document-content>".as_slice(),
        )])
        .unwrap();
        assert_eq!(read_book(ods), Err(TOO_LARGE.into()));
        assert_eq!(read_book(far_xls()), Err(TOO_LARGE.into()));
    }

    /// Two numbers at opposite corners of an XLS sheet.
    fn far_xls() -> Vec<u8> {
        fn record(out: &mut Vec<u8>, kind: u16, data: &[u8]) {
            out.extend(kind.to_le_bytes());
            out.extend((data.len() as u16).to_le_bytes());
            out.extend_from_slice(data);
        }
        let number = |row: u16, column: u16| {
            let mut data = vec![0; 14];
            data[..2].copy_from_slice(&row.to_le_bytes());
            data[2..4].copy_from_slice(&column.to_le_bytes());
            data
        };
        let mut book = Vec::new();
        record(&mut book, 0x0809, &[0, 6, 5, 0]);
        let mut sheet = 8_u32 + 8 + 4 + 4;
        record(&mut book, 0x0085, &{
            let mut data = sheet.to_le_bytes().to_vec();
            data.extend([0, 0, 1, 0]);
            data
        });
        record(&mut book, 0x000A, &[]);
        sheet = book.len() as u32;
        book[12..16].copy_from_slice(&sheet.to_le_bytes());
        record(&mut book, 0x0809, &[0, 6, 0x10, 0]);
        record(&mut book, 0x0203, &number(0, 0));
        record(&mut book, 0x0203, &number(u16::MAX, 255));
        record(&mut book, 0x000A, &[]);
        let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        std::io::Write::write_all(&mut file.create_stream("/Workbook").unwrap(), &book).unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    #[test]
    fn xlsx_never_cuts_a_large_table() {
        let wide = Sheet {
            name: "a".into(),
            rows: vec![vec![Cell::Empty; XLSX_COLUMNS + 1]],
        };
        assert!(to_xlsx(&[wide]).is_err());
        let tall = Sheet {
            name: "a".into(),
            rows: vec![Vec::new(); XLSX_ROWS + 1],
        };
        assert!(to_xlsx(&[tall]).is_err());
    }

    #[test]
    fn broken_books_are_refused() {
        assert!(read_book(b"PK\x03\x04nothing".to_vec()).is_err());
        assert!(read_book(vec![0; 64]).is_err());
    }
}
