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

/// Digits with at most one point and an exponent: no `inf`, no `nan`, no sum.
fn plain_number(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
        && text.parse::<f64>().is_ok()
}

fn separator(c: char) -> bool {
    matches!(c, ';' | ',' | '\t' | '|' | '\r' | '\n')
}

/// Text that a spreadsheet would run as a formula when it opens a CSV gets a quote mark: at the
/// start of a cell, and wherever another program may take a cell to begin, also past white space
/// and double quotes.
pub fn inert(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 1);
    if value.starts_with(['=', '+', '-', '@', '\t', '\r']) && !plain_number(value) {
        out.push('\'');
    }
    // Looked for once: a search from every sign would take quadratic time.
    let last = value.rfind(['(', '!']);
    // The start of the cell is such a place too.
    let mut after = true;
    for (at, c) in value.char_indices() {
        if separator(c) {
            after = true;
        } else if after && c != '"' && !c.is_whitespace() {
            after = false;
            let formula = match c {
                '=' | '@' => true,
                // A signed formula does harm only with a call `(` or an outside reference `!`.
                '+' | '-' => last.is_some_and(|i| i > at),
                _ => false,
            };
            // The very first character is dealt with above.
            if formula && at > 0 {
                out.push('\'');
            }
        }
        out.push(c);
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
        // What is given, and where the quote mark goes.
        for (before, rest) in [
            ("a;", "=cmd|' /C calc'!A0"),
            ("a;", "-1,1+cmd|' /C calc'!A0"),
            ("a;", "-1+cmd|' /C calc'!A0"),
            ("a;", "+1+HYPERLINK(\"x\")"),
            ("a;\"", "=1+1"),
            ("a; ", "=1+1"),
            ("a|", "@x"),
            (" ", "=1+1"),
            ("\"", "=1+1"),
            (" ", "@x"),
            ("\u{a0}", "=1+1"),
            (" ", "-1+cmd|' /C calc'!A0"),
            ("x,", "@a"),
            ("x\n", "=a"),
            ("x\r\n", "=a"),
            ("x\t", "=a"),
        ] {
            let given = format!("{before}{rest}");
            assert_eq!(inert(&given), format!("{before}'{rest}"), "{given:?}");
        }
        assert_eq!(inert("=1"), "'=1");
        for same in [
            "1;-5",
            "1;-5,5",
            "a; b, -5",
            "Shopping:\n- milk\n- eggs",
            "-5",
            "a=b",
            "",
        ] {
            assert_eq!(inert(same), same);
        }
    }

    #[test]
    fn many_signs_take_no_longer() {
        let cell = ";-".repeat(4 << 20);
        let start = std::time::Instant::now();
        assert_eq!(inert(&cell).len(), cell.len());
        assert!(start.elapsed().as_secs_f32() < 2.0, "{:?}", start.elapsed());
    }
}
