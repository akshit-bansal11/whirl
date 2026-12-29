//! Page selection.

/// Turns a selection such as `1-3,5,9-`, `odd`, `even` or `reverse` into page numbers from 1,
/// in the order asked for. `None` for text that is not a selection or selects nothing.
pub fn select(text: &str, total: u32) -> Option<Vec<u32>> {
    let text = text.trim().to_ascii_lowercase();
    let picked: Vec<u32> = match text.as_str() {
        "" | "all" => (1..=total).collect(),
        "odd" => (1..=total).step_by(2).collect(),
        "even" => (2..=total).step_by(2).collect(),
        "reverse" => (1..=total).rev().collect(),
        _ => {
            let mut out = Vec::new();
            for part in text.split(',') {
                let (a, b) = match part.split_once('-') {
                    Some((a, b)) => (end(a, 1)?, end(b, total)?),
                    None => {
                        let n = part.trim().parse().ok()?;
                        (n, n)
                    }
                };
                if a == 0 || b == 0 || a > total || b > total {
                    return None;
                }
                if a <= b {
                    out.extend(a..=b);
                } else {
                    out.extend((b..=a).rev());
                }
                // A selection may repeat pages, but not without end.
                if out.len() > 4 * total as usize {
                    return None;
                }
            }
            out
        }
    };
    (!picked.is_empty()).then_some(picked)
}

fn end(text: &str, open: u32) -> Option<u32> {
    match text.trim() {
        "" => Some(open),
        n => n.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::select;

    #[test]
    fn selections() {
        assert_eq!(select("1-2, 4", 5), Some(vec![1, 2, 4]));
        assert_eq!(select("4-", 5), Some(vec![4, 5]));
        assert_eq!(select("3-1", 5), Some(vec![3, 2, 1]));
        assert_eq!(select("Odd", 5), Some(vec![1, 3, 5]));
        assert_eq!(select("even", 5), Some(vec![2, 4]));
        assert_eq!(select("reverse", 3), Some(vec![3, 2, 1]));
        for bad in ["0", "6", "a", "1-2-3", ","] {
            assert_eq!(select(bad, 5), None, "{bad}");
        }
        assert_eq!(select("even", 1), None);
    }
}
