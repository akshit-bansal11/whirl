//! JSON, JSONL, YAML, TOML, XML and CSV as one tree.

use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::TScalarStyle;

use super::sheet::{self, Cell, Sheet};
use super::{text, xml};

const MAX_DEPTH: usize = 100;

pub fn read(bytes: &[u8], ext: &str) -> Result<Value, String> {
    let source = text::decode(bytes);
    let value = match ext {
        "json" => {
            // Checked as written first, so the message speaks of the file itself.
            serde_json::from_str::<serde::de::IgnoredAny>(&source)
                .map_err(|e| format!("broken JSON: {e}"))?;
            serde_json::from_str(&keep_exact(&source)).map_err(|e| format!("broken JSON: {e}"))?
        }
        "jsonl" => Value::Array(
            source
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| -> serde_json::Result<Value> {
                    serde_json::from_str::<serde::de::IgnoredAny>(l)?;
                    serde_json::from_str(&keep_exact(l))
                })
                .collect::<Result<_, _>>()
                .map_err(|_| "broken JSON lines")?,
        ),
        "yaml" | "yml" => read_yaml(&source)?,
        "toml" => from_toml(toml::Value::Table(
            source.parse().map_err(|_| "broken TOML")?,
        )),
        "xml" => {
            let root = xml::parse(&source)?;
            Value::Object(Map::from_iter([(root.name.clone(), from_xml(&root))]))
        }
        _ => {
            let sheet = sheet::read_csv(bytes, (ext == "tsv").then_some('\t'), "")?;
            from_sheet(&sheet)
        }
    };
    Ok(value)
}

/// A number that would not be written back letter for letter.
fn exact(token: &str) -> Option<Number> {
    token
        .parse::<Number>()
        .ok()
        .filter(|n| n.to_string() == token)
}

/// Puts quotes around the numbers of valid JSON that are not `exact`, so they stay as text.
fn keep_exact(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let (mut in_string, mut escaped, mut number) = (false, false, None);
    let mut done = 0;
    let ends = json.char_indices().chain([(json.len(), ' ')]);
    for (at, c) in ends {
        if in_string {
            in_string = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        let part = c.is_ascii_digit() || "+-.eE".contains(c);
        match number {
            None if c.is_ascii_digit() || c == '-' => number = Some(at),
            Some(start) if !part => {
                let token = &json[start..at];
                if exact(token).is_none() {
                    out.push_str(&json[done..start]);
                    out.push('"');
                    out.push_str(token);
                    out.push('"');
                    done = at;
                }
                number = None;
            }
            _ => {}
        }
        in_string = c == '"';
    }
    out.push_str(&json[done..]);
    out
}

/// `minify` only changes JSON; the other writers have one layout.
pub fn write(value: &Value, ext: &str, minify: bool) -> Result<String, String> {
    let fail = |_| "the data could not be written".to_string();
    Ok(match ext {
        "json" if minify => serde_json::to_string(value).map_err(fail)?,
        "json" => serde_json::to_string_pretty(value).map_err(fail)? + "\n",
        "jsonl" => {
            let lines = match value {
                Value::Array(items) => items.iter().collect(),
                other => vec![other],
            };
            lines.iter().map(|v| format!("{v}\n")).collect()
        }
        "yaml" => {
            let mut out = String::new();
            yaml(value, 0, &mut out);
            out
        }
        "toml" => {
            let Value::Object(_) = value else {
                return Err("TOML needs named values at the top".into());
            };
            toml::to_string_pretty(value)
                .map_err(|_| "TOML cannot hold empty (null) values here")?
        }
        "xml" => {
            let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
            match value {
                Value::Object(map) if map.len() == 1 && !map.values().any(Value::is_array) => {
                    for (k, v) in map {
                        to_xml(k, v, &mut out);
                    }
                }
                other => to_xml("root", other, &mut out),
            }
            out
        }
        _ => {
            let sheet = to_sheet(value)?;
            sheet::to_csv(&sheet, if ext == "tsv" { '\t' } else { ',' })
        }
    })
}

/// Aliases are refused: a few lines of them can unfold to gigabytes.
fn read_yaml(source: &str) -> Result<Value, String> {
    let mut parser = Parser::new_from_str(source);
    let mut docs = Vec::new();
    loop {
        let (event, _) = parser.next_token().map_err(|_| "broken YAML")?;
        match event {
            Event::StreamEnd => break,
            Event::StreamStart | Event::DocumentStart | Event::DocumentEnd | Event::Nothing => {}
            first => docs.push(yaml_node(&mut parser, first, 0)?),
        }
    }
    Ok(match docs.len() {
        0 => Value::Null,
        1 => docs.remove(0),
        _ => Value::Array(docs),
    })
}

fn yaml_node<T: Iterator<Item = char>>(
    parser: &mut Parser<T>,
    event: Event,
    depth: usize,
) -> Result<Value, String> {
    if depth > MAX_DEPTH {
        return Err("YAML is nested too deeply".into());
    }
    let next = |p: &mut Parser<T>| p.next_token().map(|t| t.0).map_err(|_| "broken YAML");
    Ok(match event {
        Event::Scalar(text, style, _, _) => {
            if style == TScalarStyle::Plain {
                scalar(&text)
            } else {
                Value::String(text)
            }
        }
        Event::SequenceStart(..) => {
            let mut items = Vec::new();
            loop {
                match next(parser)? {
                    Event::SequenceEnd => break Value::Array(items),
                    e => items.push(yaml_node(parser, e, depth + 1)?),
                }
            }
        }
        Event::MappingStart(..) => {
            let mut map = Map::new();
            loop {
                let key = match next(parser)? {
                    Event::MappingEnd => break Value::Object(map),
                    Event::Scalar(k, ..) => k,
                    _ => return Err("YAML keys must be plain text".into()),
                };
                let e = next(parser)?;
                map.insert(key, yaml_node(parser, e, depth + 1)?);
            }
        }
        Event::Alias(_) => return Err("YAML aliases are not accepted".into()),
        _ => return Err("broken YAML".into()),
    })
}

fn scalar(text: &str) -> Value {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => Value::Null,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ => exact(text)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(text.to_string())),
    }
}

/// Block style. Strings and keys are written as JSON strings, which YAML reads as they are.
fn yaml(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (k, v) in map {
                out.push_str(&format!("{pad}{}:", Value::String(k.clone())));
                entry(v, indent, out);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for v in items {
                out.push_str(&format!("{pad}-"));
                entry(v, indent, out);
            }
        }
        other => out.push_str(&format!("{pad}{other}\n")),
    }
}

fn entry(v: &Value, indent: usize, out: &mut String) {
    let nested =
        v.as_object().is_some_and(|m| !m.is_empty()) || v.as_array().is_some_and(|a| !a.is_empty());
    if nested {
        out.push('\n');
        yaml(v, indent + 2, out);
    } else {
        out.push_str(&format!(" {v}\n"));
    }
}

fn from_toml(value: toml::Value) -> Value {
    match value {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::from(i),
        toml::Value::Float(f) => Number::from_f64(f).map_or(Value::Null, Value::Number),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(a) => Value::Array(a.into_iter().map(from_toml).collect()),
        toml::Value::Table(t) => {
            Value::Object(t.into_iter().map(|(k, v)| (k, from_toml(v))).collect())
        }
    }
}

/// Attributes become `@name`, text beside them `#text`, repeated elements a list.
fn from_xml(e: &xml::Elem) -> Value {
    if e.attrs.is_empty() && e.elems().next().is_none() {
        return Value::String(e.text());
    }
    let mut map = Map::new();
    for (k, v) in &e.attrs {
        map.insert(format!("@{k}"), Value::String(v.clone()));
    }
    let mut own = String::new();
    for child in &e.children {
        match child {
            xml::Node::Text(t) => own.push_str(t),
            xml::Node::Elem(c) => {
                let value = from_xml(c);
                match map.get_mut(&c.name) {
                    None => {
                        map.insert(c.name.clone(), value);
                    }
                    Some(Value::Array(list)) => list.push(value),
                    Some(first) => {
                        let first = first.take();
                        map.insert(c.name.clone(), Value::Array(vec![first, value]));
                    }
                }
            }
        }
    }
    if !own.trim().is_empty() {
        map.insert("#text".into(), Value::String(own.trim().to_string()));
    }
    Value::Object(map)
}

/// A key that is not a legal element name has its odd letters replaced by `_`.
fn tag(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "_-.:".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !out.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        out.insert(0, '_');
    }
    out
}

fn to_xml(name: &str, value: &Value, out: &mut String) {
    if let Value::Array(items) = value {
        // A list inside a list, or at the top, needs an element of its own around it.
        if name == "root" || items.iter().any(Value::is_array) {
            let outer = tag(name);
            out.push_str(&format!("<{outer}>"));
            items.iter().for_each(|v| to_xml("item", v, out));
            out.push_str(&format!("</{outer}>\n"));
        } else {
            items.iter().for_each(|v| to_xml(name, v, out));
        }
        return;
    }
    let name = tag(name);
    out.push('<');
    out.push_str(&name);
    let plain = |v: &Value| match v {
        Value::String(s) => xml::escape(s),
        Value::Null => String::new(),
        other => xml::escape(&other.to_string()),
    };
    match value {
        Value::Object(map) => {
            let is_attr =
                |k: &str, v: &Value| k.starts_with('@') && !v.is_object() && !v.is_array();
            for (k, v) in map.iter().filter(|(k, v)| is_attr(k, v)) {
                out.push_str(&format!(" {}=\"{}\"", tag(&k[1..]), plain(v)));
            }
            out.push('>');
            for (k, v) in map.iter().filter(|(k, v)| !is_attr(k, v)) {
                if k == "#text" {
                    out.push_str(&plain(v));
                } else {
                    to_xml(k, v, out);
                }
            }
        }
        scalar => {
            out.push('>');
            out.push_str(&plain(scalar));
        }
    }
    out.push_str(&format!("</{name}>\n"));
}

/// The first row names the columns. A column without a name of its own is called as a sheet
/// calls it, and every row is as wide as the widest.
pub fn from_sheet(sheet: &Sheet) -> Value {
    let width = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut rows = sheet.rows.iter();
    let Some(head) = rows.next() else {
        return Value::Array(Vec::new());
    };
    let mut names: Vec<String> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for i in 0..width {
        let mut name = head.get(i).map(Cell::show).unwrap_or_default();
        if name.is_empty() || taken.contains(&name) {
            name = sheet::column(i);
            while taken.contains(&name) {
                name.push('_');
            }
        }
        taken.insert(name.clone());
        names.push(name);
    }
    let rows = rows.map(|row| {
        let map = names.iter().enumerate().map(|(i, n)| {
            let value = match row.get(i).unwrap_or(&Cell::Empty) {
                Cell::Empty => Value::Null,
                Cell::Text(t) => Value::String(t.clone()),
                Cell::Bool(b) => Value::Bool(*b),
                Cell::Number(n) => n
                    .to_string()
                    .parse::<Number>()
                    .map_or(Value::Null, Value::Number),
            };
            (n.clone(), value)
        });
        Value::Object(map.collect())
    });
    Value::Array(rows.collect())
}

/// A list of records makes one row each; a single record makes one row.
pub fn to_sheet(value: &Value) -> Result<Sheet, String> {
    let list = match value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => match map.values().next() {
            Some(v @ (Value::Array(_) | Value::Object(_))) if map.len() == 1 => return to_sheet(v),
            _ => vec![value.clone()],
        },
        _ => return Err("this data is not a table".into()),
    };
    let mut names: Vec<&String> = Vec::new();
    for item in &list {
        for key in item.as_object().into_iter().flat_map(Map::keys) {
            if !names.contains(&key) {
                names.push(key);
            }
        }
        if names.len() > 16_384 {
            return Err("too many columns".into());
        }
    }
    let cell = |v: Option<&Value>| match v {
        None | Some(Value::Null) => Cell::Empty,
        Some(Value::Bool(b)) => Cell::Bool(*b),
        Some(Value::String(s)) => Cell::Text(s.clone()),
        // A sheet keeps 15 digits; a whole number that does not survive that stays text.
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if n.is_f64() || (f.abs() < 1e15 && f.to_string() == n.to_string()) => {
                Cell::Number(f)
            }
            _ => Cell::Text(n.to_string()),
        },
        Some(nested) => Cell::Text(nested.to_string()),
    };
    let width = list
        .iter()
        .filter_map(|i| i.as_array().map(Vec::len))
        .fold(names.len().max(1), usize::max);
    if list.len().saturating_mul(width) > 4_000_000 {
        return Err("the table is too large".into());
    }
    let mut rows = Vec::new();
    if !names.is_empty() {
        rows.push(names.iter().map(|n| Cell::Text((*n).clone())).collect());
    }
    for item in &list {
        rows.push(match item {
            Value::Object(map) => names.iter().map(|n| cell(map.get(*n))).collect(),
            Value::Array(items) => items.iter().map(|v| cell(Some(v))).collect(),
            scalar => vec![cell(Some(scalar))],
        });
    }
    Ok(Sheet {
        name: "Sheet1".into(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::csv;

    const JSON: &str =
        r#"{"a":{"name":"x: y","n":2,"ok":true,"list":[{"k":"1"},{"k":"two\nlines"}]}}"#;

    #[test]
    fn json_survives_yaml_toml_and_jsonl() {
        let value = read(JSON.as_bytes(), "json").unwrap();
        for ext in ["json", "yaml", "toml"] {
            let text = write(&value, ext, false).unwrap();
            assert_eq!(read(text.as_bytes(), ext).unwrap(), value, "{ext}: {text}");
        }
        let lines = write(&value, "jsonl", false).unwrap();
        assert_eq!(read(lines.as_bytes(), "jsonl").unwrap()[0], value);
        assert!(!write(&value, "json", true).unwrap().contains('\n'));
    }

    #[test]
    fn xml_and_csv_keep_names_and_values() {
        let value = read(b"<r id=\"7\"><i>a</i><i>b &amp; c</i></r>", "xml").unwrap();
        let again = read(write(&value, "xml", false).unwrap().as_bytes(), "xml").unwrap();
        assert_eq!(again, value);
        let table = read(b"name;n\nx;2\n", "csv").unwrap();
        assert_eq!(table[0]["n"], 2.0);
        assert_eq!(
            csv::write(&to_sheet(&table).unwrap().strings(), ','),
            "name,n\r\nx,2\r\n"
        );
    }

    #[test]
    fn a_row_wider_than_the_header_loses_nothing() {
        let value = read(b"a,,a\n1,2,3,4\n", "csv").unwrap();
        let row = value[0].as_object().unwrap();
        assert_eq!(row.keys().collect::<Vec<_>>(), ["a", "B", "C", "D"]);
        assert_eq!(row["D"], 4);
    }

    #[test]
    fn numbers_that_would_change_stay_text() {
        let json = br#"[{"long":12345678901234567890123,"zero":1.50,"id":9007199254740993,"n":2.5,"s":"1.50 \" 7"}]"#;
        let value = read(json, "json").unwrap();
        assert_eq!(value[0]["long"], "12345678901234567890123");
        assert_eq!(value[0]["zero"], "1.50");
        assert_eq!(value[0]["n"], 2.5);
        assert_eq!(value[0]["s"], "1.50 \" 7");
        let yaml = read(b"a: 1.50\nb: 123456789012345678901\nc: -7\n", "yaml").unwrap();
        assert_eq!(yaml["a"], "1.50");
        assert_eq!(yaml["b"], "123456789012345678901");
        assert_eq!(yaml["c"], -7);
        let sheet = to_sheet(&value).unwrap();
        assert!(sheet.rows[1].contains(&Cell::Text("9007199254740993".into())));
    }

    #[test]
    fn hostile_and_broken_data_is_refused() {
        assert!(read(b"a: &a [x]\nb: [*a, *a]\n", "yaml").is_err());
        assert!(read("[".repeat(10_000).as_bytes(), "yaml").is_err());
        assert!(read("[".repeat(10_000).as_bytes(), "json").is_err());
        assert!(read(b"{", "json").is_err());
        assert!(read(b"<!DOCTYPE x><x/>", "xml").is_err());
    }
}
