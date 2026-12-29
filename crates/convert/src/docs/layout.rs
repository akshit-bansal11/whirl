//! JSON laid out or packed without reading it into a tree, so key order and numbers stay as
//! written.

const MAX_DEPTH: usize = 128;

/// Changes only the space between the tokens, so key order and numbers stay as written.
pub fn lay_out(json: &[u8], indent: bool, limit: usize) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::with_capacity(json.len());
    let (mut in_string, mut escaped, mut depth) = (false, false, 0usize);
    let new_line = |out: &mut Vec<u8>, depth: usize| {
        if indent {
            out.push(b'\n');
            out.extend(std::iter::repeat_n(b' ', depth * 2));
        }
    };
    for &byte in json {
        if in_string {
            out.push(byte);
            in_string = escaped || byte != b'"';
            escaped = !escaped && byte == b'\\';
            continue;
        }
        let empty = matches!(
            (out.iter().rev().find(|b| !b.is_ascii_whitespace()), byte),
            (Some(b'{'), b'}') | (Some(b'['), b']')
        );
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'{' | b'[' => {
                out.push(byte);
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err("The JSON is nested too deeply");
                }
                new_line(&mut out, depth);
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if empty {
                    while out.last().is_some_and(u8::is_ascii_whitespace) {
                        out.pop();
                    }
                } else {
                    new_line(&mut out, depth);
                }
                out.push(byte);
            }
            b',' => {
                out.push(byte);
                new_line(&mut out, depth);
            }
            b':' => {
                out.push(byte);
                if indent {
                    out.push(b' ');
                }
            }
            _ => {
                in_string = byte == b'"';
                out.push(byte);
            }
        }
        if out.len() > limit {
            return Err("The result would be too large");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    #[test]
    fn format_and_minify() {
        let text = br#"{"b":[1.50,{}],"a":"x \" {,"}"#;
        let bench = Bench::new(&[("a.json", text)]);
        let laid = bench.run("format", None).expect("format");
        let laid = std::fs::read_to_string(&laid[0]).expect("output");
        assert_eq!(
            laid,
            "{\n  \"b\": [\n    1.50,\n    {}\n  ],\n  \"a\": \"x \\\" {,\"\n}"
        );
        assert_eq!(lay_out(laid.as_bytes(), false, 1 << 20).unwrap(), text);
    }

    #[test]
    fn deep_nesting_and_large_results_are_refused() {
        let deep = |n| [b"[".repeat(n), b"]".repeat(n)].concat();
        assert!(lay_out(&deep(128), true, 1 << 20).is_ok());
        assert!(lay_out(&deep(129), true, 1 << 20).is_err());
        assert!(lay_out(&deep(100), true, 1000).is_err());
        let bench = Bench::new(&[("a.json", &deep(100_000))]);
        assert!(bench.run("format", None).is_err());
    }

    #[test]
    fn broken_json_is_refused() {
        let bench = Bench::new(&[("a.json", b"{\"a\":")]);
        let error = bench.run("format", None).expect_err("refused");
        assert_eq!(error.0, "This is not valid JSON");
    }
}
