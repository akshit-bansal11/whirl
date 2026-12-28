//! Workbooks: one model, read from and written to every sheet format.

use std::io::Cursor;

use calamine::{Data, Reader};

use super::{csv, pack, text, xml};

const MAX_CELLS: usize = 4_000_000;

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
    let clock = format!(
        "{:02}:{:02}:{:02}",
        time / 3600,
        time / 60 % 60,
        time % 60
    );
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

/// XLSX, XLSM, XLS, XLSB and ODS. The format is read from the content.
pub fn read_book(bytes: Vec<u8>) -> Result<Vec<Sheet>, String> {
    let bad = "the workbook is damaged or protected";
    if bytes.starts_with(b"PK") {
        // Unpack every part once under the limit before the reader does it without one.
        let mut package = pack::Pack::open(bytes.clone())?;
        for name in package.names() {
            package.read(&name)?;
        }
    }
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| bad)?;
    let mut sheets = Vec::new();
    let mut cells = 0usize;
    for name in book.sheet_names() {
        let range = book.worksheet_range(&name).map_err(|_| bad)?;
        let (top, left) = range.start().unwrap_or((0, 0));
        let (height, width) = range.get_size();
        cells = cells.saturating_add((top as usize + height) * (left as usize + width));
        if cells > MAX_CELLS {
            return Err("the workbook is too large".into());
        }
        let mut rows = vec![Vec::new(); top as usize];
        for row in range.rows() {
            let mut out = vec![Cell::Empty; left as usize];
            out.extend(row.iter().map(|d| match d {
                Data::Empty => Cell::Empty,
                Data::Int(n) => Cell::Number(*n as f64),
                Data::Float(n) => Cell::Number(*n),
                Data::Bool(b) => Cell::Bool(*b),
                Data::DateTime(d) => Cell::Text(date(d.as_f64())),
                Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => {
                    Cell::Text(s.clone())
                }
                Data::Error(e) => Cell::Text(e.to_string()),
            }));
            rows.push(out);
        }
        sheets.push(Sheet { name, rows });
    }
    Ok(sheets)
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

fn column(mut i: usize) -> String {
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
    let root = format!("{HEAD}<Relationships xmlns=\"{PKG}/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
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
    let mut body = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" office:version=\"1.2\"><office:body><office:spreadsheet>");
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
    let manifest = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{MIME}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>");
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

    #[test]
    fn broken_books_are_refused() {
        assert!(read_book(b"PK\x03\x04nothing".to_vec()).is_err());
        assert!(read_book(vec![0; 64]).is_err());
    }
}
