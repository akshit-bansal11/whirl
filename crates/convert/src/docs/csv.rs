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

/// Text that a spreadsheet would run as a formula when it opens a CSV gets a quote mark: at the
/// start of a cell, and after anything another program may take for the end of one. A plain
/// number is left as it is.
pub fn inert(value: &str) -> String {
    let start = value.starts_with(['=', '+', '-', '@', '\t', '\r']) && value.parse::<f64>().is_err();
    let mut out = String::with_capacity(value.len() + 1);
    if start {
        out.push('\'');
    }
    let mut after = false;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let formula = match c {
            '=' | '@' => true,
            // `;-5` is a number, `;-cmd` is not.
            '+' | '-' => !chars.peek().is_some_and(|n| n.is_ascii_digit() || *n == '.'),
            _ => false,
        };
        if after && formula {
            out.push('\'');
        }
        out.push(c);
        after = matches!(c, ';' | ',' | '\t' | '|' | '\n' | '\r');
    }
    out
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

    #[test]
    fn no_formula_hides_behind_another_separator() {
        let harmful = "a;=cmd|' /C calc'!A0";
        assert_eq!(inert(harmful), "a;'=cmd|' /C calc'!A0");
        for (given, made) in [
            ("=1", "'=1"),
            ("x,@a", "x,'@a"),
            ("x\t+a", "x\t'+a"),
            ("x|-a", "x|'-a"),
            ("x\n=a", "x\n'=a"),
            ("x\r\n=a", "x\r\n'=a"),
        ] {
            assert_eq!(inert(given), made);
        }
        for same in ["a; b, -5", "1;-5", "-5", "x;+.5", "a=b", ""] {
            assert_eq!(inert(same), same);
        }
    }
}
