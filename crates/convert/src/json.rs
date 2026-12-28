//! JSON laid out or packed. The smallest family, and the example for the others.

use std::path::PathBuf;

use serde::de::IgnoredAny;

use crate::{Ctx, Error, Family, Job, Kind, Offer};

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: &[],
};

fn offers(inputs: &[Kind], _count: usize) -> Vec<Offer> {
    if inputs.is_empty() || !inputs.iter().all(|k| k.ext() == "json") {
        return Vec::new();
    }
    vec![
        Offer::tool("format", "Format", "FileText"),
        Offer::tool("minify", "Minify", "Minimize2"),
    ]
}

/// Changes only the space between the tokens, so key order and numbers stay as written.
fn lay_out(json: &[u8], indent: bool) -> Vec<u8> {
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
    }
    out
}

fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let source = &job.inputs[0];
    let bytes = ctx.read(source)?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    // Refuses nesting deeper than 128, so the layout cannot grow without bound.
    serde_json::from_slice::<IgnoredAny>(bytes)
        .map_err(|_| Error::new("This is not valid JSON"))?;
    let path = ctx.output(source, "json");
    std::fs::write(&path, lay_out(bytes, job.to == "format"))?;
    Ok(vec![path])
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
        assert_eq!(lay_out(laid.as_bytes(), false), text);
    }

    #[test]
    fn broken_json_is_refused() {
        let bench = Bench::new(&[("a.json", b"{\"a\":")]);
        let error = bench.run("format", None).expect_err("refused");
        assert_eq!(error.0, "This is not valid JSON");
    }
}
