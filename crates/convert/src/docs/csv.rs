//! CSV and TSV as rows of text.

const MAX_CELLS: usize = 4_000_000;

/// The separator that splits the first lines most evenly, comma if nothing does.
pub fn detect(text: &str) -> char {
    let mut best = (',', 0usize);
    for sep in [',', ';', '\t', '|'] {
        let sample: String = text.chars().take(64 * 1024).collect();
        let Ok(rows) = parse(&sample, sep) else {
            continue;
        };
        let first = rows.first().map_or(0, Vec::len);
        if first < 2 {
            continue;
        }
        let even = rows.iter().take(20).filter(|r| r.len() == first).count();
        let score = even * 1000 + first.min(999);
        if score > best.1 {
            best = (sep, score);
        }
    }
    best.0
}

pub fn parse(text: &str, sep: char) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut cells = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                cell.push(c);
            } else if chars.peek() == Some(&'"') {
                chars.next();
                cell.push('"');
            } else {
                quoted = false;
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
            cells += 1;
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            cells += 1;
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
        if cells > MAX_CELLS {
            return Err("the table is too large".into());
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

pub fn write(rows: &[Vec<String>], sep: char) -> String {
    let mut out = String::new();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                out.push(sep);
            }
            if cell.contains([sep, '"', '\n', '\r']) {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_round_trips() {
        let text = "a;b;c\r\n\"1;2\";\"say \"\"hi\"\"\";\n";
        assert_eq!(detect(text), ';');
        let rows = parse(text, ';').unwrap();
        assert_eq!(rows[1], ["1;2", "say \"hi\"", ""]);
        assert_eq!(parse(&write(&rows, '\t'), '\t').unwrap(), rows);
    }
}
