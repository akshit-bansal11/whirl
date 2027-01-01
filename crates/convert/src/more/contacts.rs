//! Contacts and calendar entries: VCF and ICS to CSV and JSON, and VCF out of a CSV whose first
//! row names its columns. Pictures and other attached data are left out, links are only text.

use std::path::{Path, PathBuf};

use encoding_rs::Encoding;
use serde_json::{Map, Value};

use crate::docs::{csv, text};
use crate::{Ctx, Error, Job, Kind, Offer};

pub(super) const KINDS: &[&str] = &["vcf", "ics"];

const MAX_INPUT: u64 = 32 << 20;
const MAX_ENTRIES: usize = 100_000;

/// The columns of the tables, in order. An entry only uses those of its kind.
const CARD: &[&str] = &[
    "Name",
    "Given Name",
    "Family Name",
    "Nickname",
    "Organization",
    "Job Title",
    "Email",
    "Phone",
    "Address",
    "Birthday",
    "Website",
    "Note",
];
const EVENT: &[&str] = &[
    "Type",
    "Summary",
    "Start",
    "End",
    "Due",
    "Location",
    "Description",
    "Status",
    "Organizer",
    "Attendees",
    "Categories",
    "Repeats",
    "Website",
    "UID",
];

type Entry = Vec<(&'static str, String)>;

pub(super) fn offers(inputs: &[Kind]) -> Vec<Offer> {
    if inputs.iter().all(|k| k.is_any(KINDS)) {
        vec![
            Offer::format("csv", "CSV", "lib:table"),
            Offer::format("json", "JSON", "lib:braces"),
        ]
    } else if inputs.iter().all(|k| k.ext() == "csv") {
        vec![Offer::format("vcf", "VCF contacts", "lib:contact")]
    } else {
        Vec::new()
    }
}

pub(super) fn convert(
    job: &Job,
    ctx: &Ctx,
    source: &Path,
    kind: &str,
) -> Result<Vec<PathBuf>, Error> {
    let bytes = super::read(ctx, source, MAX_INPUT)?;
    let out = if job.to == "vcf" {
        let out = from_csv(&text::decode(&bytes))?;
        // Done only if it opens again.
        read(out.as_bytes(), "vcf")?;
        out.into_bytes()
    } else {
        let (entries, columns) = read(&bytes, kind)?;
        match job.to {
            "csv" => table(&entries, columns)?,
            "json" => json(&entries)?,
            _ => return Err(Error::new("These files cannot be converted like that")),
        }
    };
    Ok(vec![super::save(ctx, source, job.to, &out)?])
}

fn table(entries: &[Entry], columns: &[&str]) -> Result<Vec<u8>, Error> {
    let used: Vec<&str> = columns
        .iter()
        .copied()
        .filter(|c| entries.iter().any(|e| e.iter().any(|(k, _)| k == c)))
        .collect();
    let mut rows = vec![used.iter().map(|c| (*c).to_string()).collect::<Vec<_>>()];
    for e in entries {
        rows.push(
            used.iter()
                .map(|c| {
                    e.iter()
                        .find(|(k, _)| k == c)
                        .map_or_else(String::new, |(_, v)| super::inert(v))
                })
                .collect(),
        );
    }
    text::encode(&csv::write(&rows, ','), "utf8bom").map_err(Error)
}

fn json(entries: &[Entry]) -> Result<Vec<u8>, Error> {
    let all: Vec<Value> = entries
        .iter()
        .map(|e| {
            let map: Map<String, Value> = e
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone().into()))
                .collect();
            map.into()
        })
        .collect();
    serde_json::to_vec_pretty(&all).map_err(|_| Error::new("The list could not be written"))
}

/// One property line: its name, its parameters and its value, still as written.
struct Line {
    name: String,
    params: String,
    value: String,
}

/// Joins folded lines: one that starts with a space goes on the one before, and a
/// quoted-printable line that ends in "=" takes the next.
fn lines(source: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut soft = false;
    // Whether the colon of the line being joined has come, and what stood before it.
    let (mut named, mut printable) = (false, false);
    for line in source.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let piece = match out.last_mut() {
            Some(last) if soft => {
                last.pop();
                last.push_str(line);
                line
            }
            Some(last) if line.starts_with([' ', '\t']) => {
                last.push_str(&line[1..]);
                &line[1..]
            }
            _ => {
                out.push(line.to_string());
                (named, printable) = (false, false);
                line
            }
        };
        let Some(last) = out.last() else { continue };
        // Looked at once for each line, when its colon arrives.
        if !named && piece.contains(':') {
            named = true;
            printable = last
                .split_once(':')
                .is_some_and(|(p, _)| p.to_ascii_uppercase().contains("QUOTED-PRINTABLE"));
        }
        soft = printable && last.ends_with('=');
    }
    out
}

/// `group.NAME;PARAM=x;PARAM="a:b":value`
fn split(line: &str) -> Option<Line> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    let name = name.rsplit('.').next().unwrap_or(name);
    Some(Line {
        name: name.to_ascii_uppercase(),
        params: params.to_string(),
        value: value.to_string(),
    })
}

impl Line {
    fn param(&self, key: &str) -> Option<&str> {
        self.params.split(';').find_map(|p| {
            let (k, v) = p.split_once('=')?;
            k.eq_ignore_ascii_case(key).then(|| v.trim_matches('"'))
        })
    }

    /// The value with the old quoted-printable form and its character set taken off.
    fn decoded(&self) -> String {
        if !self
            .params
            .to_ascii_uppercase()
            .contains("QUOTED-PRINTABLE")
        {
            return self.value.clone();
        }
        let raw = self.value.as_bytes();
        let mut bytes = Vec::with_capacity(raw.len());
        let mut at = 0;
        while at < raw.len() {
            let hex = raw
                .get(at + 1..at + 3)
                .filter(|_| raw[at] == b'=')
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            bytes.push(hex.unwrap_or(raw[at]));
            at += if hex.is_some() { 3 } else { 1 };
        }
        match self
            .param("CHARSET")
            .and_then(|c| Encoding::for_label(c.as_bytes()))
        {
            Some(e) => e.decode(&bytes).0.into_owned(),
            None => text::decode(&bytes),
        }
    }
}

/// Takes the escapes off and cuts at each bare `separator`.
fn parts(value: &str, separator: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        let last = out.len() - 1;
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out[last].push('\n'),
                Some(other) => out[last].push(other),
                None => {}
            }
        } else if c == separator {
            out.push(String::new());
        } else {
            out[last].push(c);
        }
    }
    out
}

fn plain(value: &str) -> String {
    // No separator that cannot be in the text.
    parts(value, '\0').join("")
}

fn joined(value: &str, separator: char, with: &str) -> String {
    let mut all = parts(value, separator);
    all.retain(|p| !p.trim().is_empty());
    all.join(with)
}

/// Adds to the column, after "; " if it holds something already.
fn put(entry: &mut Entry, column: &'static str, value: String) {
    if value.trim().is_empty() {
        return;
    }
    match entry.iter_mut().find(|(k, _)| *k == column) {
        Some((_, v)) => {
            v.push_str("; ");
            v.push_str(&value);
        }
        None => entry.push((column, value)),
    }
}

/// `20261231T235959Z` as `2026-12-31 23:59:59 UTC`; anything else stays as it is.
fn date(line: &Line) -> String {
    let v = line.value.trim();
    let digits =
        |r: std::ops::Range<usize>| v.get(r).filter(|p| p.bytes().all(|b| b.is_ascii_digit()));
    let (Some(y), Some(m), Some(d)) = (digits(0..4), digits(4..6), digits(6..8)) else {
        return v.to_string();
    };
    let mut out = format!("{y}-{m}-{d}");
    if v.get(8..9) == Some("T")
        && let (Some(h), Some(min), Some(s)) = (digits(9..11), digits(11..13), digits(13..15))
    {
        out.push_str(&format!(" {h}:{min}:{s}"));
        if v.ends_with('Z') {
            out.push_str(" UTC");
        } else if let Some(zone) = line.param("TZID") {
            out.push_str(&format!(" {zone}"));
        }
    }
    out
}

fn card(line: &Line, entry: &mut Entry) {
    let value = line.decoded();
    match line.name.as_str() {
        "FN" => put(entry, "Name", plain(&value)),
        "N" => {
            let n = parts(&value, ';');
            put(entry, "Family Name", n.first().cloned().unwrap_or_default());
            put(entry, "Given Name", n.get(1).cloned().unwrap_or_default());
        }
        "NICKNAME" => put(entry, "Nickname", plain(&value)),
        "ORG" => put(entry, "Organization", joined(&value, ';', ", ")),
        "TITLE" => put(entry, "Job Title", plain(&value)),
        "EMAIL" => put(entry, "Email", plain(&value)),
        "TEL" => put(
            entry,
            "Phone",
            plain(value.strip_prefix("tel:").unwrap_or(&value)),
        ),
        "ADR" => put(entry, "Address", joined(&value, ';', ", ")),
        "BDAY" => put(entry, "Birthday", plain(&value)),
        "URL" => put(entry, "Website", plain(&value)),
        "NOTE" => put(entry, "Note", plain(&value)),
        _ => {}
    }
}

fn event(line: &Line, entry: &mut Entry) {
    let value = line.decoded();
    let who = || {
        let address = value
            .strip_prefix("mailto:")
            .or_else(|| value.strip_prefix("MAILTO:"));
        match (line.param("CN"), address) {
            (Some(name), Some(address)) => format!("{name} <{address}>"),
            (name, address) => name.or(address).unwrap_or(&value).to_string(),
        }
    };
    match line.name.as_str() {
        "SUMMARY" => put(entry, "Summary", plain(&value)),
        "DTSTART" => put(entry, "Start", date(line)),
        "DTEND" => put(entry, "End", date(line)),
        "DUE" => put(entry, "Due", date(line)),
        "LOCATION" => put(entry, "Location", plain(&value)),
        "DESCRIPTION" => put(entry, "Description", plain(&value)),
        "STATUS" => put(entry, "Status", plain(&value)),
        "ORGANIZER" => put(entry, "Organizer", who()),
        "ATTENDEE" => put(entry, "Attendees", who()),
        "CATEGORIES" => put(entry, "Categories", joined(&value, ',', ", ")),
        "RRULE" => put(entry, "Repeats", value),
        "URL" => put(entry, "Website", value),
        "UID" => put(entry, "UID", value),
        _ => {}
    }
}

fn read(bytes: &[u8], kind: &str) -> Result<(Vec<Entry>, &'static [&'static str]), Error> {
    let cards = kind == "vcf";
    let mut entries: Vec<Entry> = Vec::new();
    let mut current: Option<Entry> = None;
    // Blocks inside an entry, such as an alarm, are not part of it.
    let mut inside = 0u32;
    for line in lines(&text::decode(bytes)) {
        let Some(line) = split(&line) else { continue };
        let block = line.value.trim().to_ascii_uppercase();
        let wanted = if cards {
            block == "VCARD"
        } else {
            block == "VEVENT" || block == "VTODO"
        };
        match line.name.as_str() {
            "BEGIN" if current.is_some() => inside = inside.saturating_add(1),
            "BEGIN" if wanted => {
                let mut entry = Entry::new();
                if !cards {
                    let what = if block == "VEVENT" { "Event" } else { "Task" };
                    entry.push(("Type", what.to_string()));
                }
                current = Some(entry);
            }
            "END" if inside > 0 => inside -= 1,
            "END" if wanted => {
                if let Some(entry) = current.take() {
                    if entries.len() >= MAX_ENTRIES {
                        return Err(Error::new("The file holds too much"));
                    }
                    entries.push(entry);
                }
            }
            _ => {
                if let Some(entry) = current.as_mut().filter(|_| inside == 0) {
                    if cards {
                        card(&line, entry);
                    } else {
                        event(&line, entry);
                    }
                }
            }
        }
    }
    if entries.is_empty() {
        return Err(Error::new(if cards {
            "There are no contacts inside"
        } else {
            "There are no events or tasks inside"
        }));
    }
    Ok((entries, if cards { CARD } else { EVENT }))
}

/// The column a heading stands for. Case, spaces and marks do not matter.
fn heading(name: &str) -> Option<&'static str> {
    let key: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    Some(match key.as_str() {
        "name" | "fullname" | "displayname" => "Name",
        "firstname" | "givenname" => "Given Name",
        "lastname" | "familyname" | "surname" => "Family Name",
        "nickname" => "Nickname",
        "organization" | "organisation" | "company" => "Organization",
        "jobtitle" | "title" | "organizationtitle" => "Job Title",
        "email" | "emailaddress" | "mail" | "email1value" | "email2value" => "Email",
        "phone" | "phonenumber" | "mobile" | "mobilephone" | "telephone" | "tel" | "homephone"
        | "businessphone" | "phone1value" | "phone2value" => "Phone",
        "address" => "Address",
        "birthday" | "birthdate" => "Birthday",
        "website" | "url" | "webpage" => "Website",
        "note" | "notes" => "Note",
        _ => return None,
    })
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace("\r\n", "\\n")
        .replace(['\r', '\n'], "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

/// Writes one line, folded at 75 bytes without cutting a letter in two.
fn fold(out: &mut String, line: &str) {
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

fn from_csv(source: &str) -> Result<String, Error> {
    let rows = csv::parse(source, csv::detect(source)).map_err(Error)?;
    let Some((head, rows)) = rows.split_first() else {
        return Err(Error::new("The table is empty"));
    };
    let columns: Vec<_> = head.iter().map(|h| heading(h)).collect();
    let known = |wanted: &[&str]| columns.iter().flatten().any(|c| wanted.contains(c));
    if !known(&["Name", "Given Name", "Family Name", "Email", "Phone"]) {
        return Err(Error::new(
            "The first row needs headings such as Name, Email or Phone",
        ));
    }
    if rows.len() > MAX_ENTRIES {
        return Err(Error::new("The file holds too much"));
    }
    let mut out = String::new();
    for row in rows {
        let cells: Vec<(&str, &str)> = columns
            .iter()
            .zip(row)
            // A quote mark that only kept a spreadsheet from running the cell is taken off.
            .filter_map(|(c, v)| {
                let v = v.trim();
                let kept = v
                    .strip_prefix('\'')
                    .filter(|r| r.starts_with(['=', '+', '-', '@']));
                Some(((*c)?, kept.unwrap_or(v)))
            })
            .filter(|(_, v)| !v.is_empty())
            .collect();
        if cells.is_empty() {
            continue;
        }
        let get = |name: &str| {
            cells
                .iter()
                .find(|(c, _)| *c == name)
                .map_or("", |(_, v)| *v)
        };
        let (given, family) = (get("Given Name"), get("Family Name"));
        let whole = [given, family].join(" ").trim().to_string();
        let name = [
            get("Name"),
            &whole,
            get("Organization"),
            get("Email"),
            get("Phone"),
        ]
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or("");
        out.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
        fold(&mut out, &format!("FN:{}", escape(name)));
        fold(
            &mut out,
            &format!("N:{};{};;;", escape(family), escape(given)),
        );
        for &(column, value) in &cells {
            let line = match column {
                "Nickname" => "NICKNAME:",
                "Organization" => "ORG:",
                "Job Title" => "TITLE:",
                "Email" => "EMAIL:",
                "Phone" => "TEL:",
                // The whole address as the street.
                "Address" => "ADR:;;",
                "Birthday" => "BDAY:",
                "Website" => "URL:",
                "Note" => "NOTE:",
                _ => continue,
            };
            let end = if column == "Address" { ";;;;" } else { "" };
            fold(&mut out, &format!("{line}{}{end}", escape(value)));
        }
        out.push_str("END:VCARD\r\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    fn made(name: &str, bytes: &[u8], to: &str) -> String {
        let bench = Bench::new(&[(name, bytes)]);
        let out = bench.run(to, None).expect(to);
        text::decode(&std::fs::read(&out[0]).expect("output"))
    }

    #[test]
    fn cards_and_events_become_tables_and_lists() {
        let vcf = "BEGIN:VCARD\r\nVERSION:2.1\r\nN;CHARSET=ISO-8859-1;ENCODING=QUOTED-PRINTABLE:M=FCller;J=\r\n=FCrgen\r\nFN:J M\r\nitem1.TEL;TYPE=CELL:+49 1\r\nTEL:2\r\nNOTE:a long\r\n  folded\\, note\r\nPHOTO;ENCODING=BASE64:AAAA\r\nEND:VCARD\r\n";
        let out = made("a.vcf", vcf.as_bytes(), "csv");
        assert!(out.contains("Müller") && out.contains("Jürgen"), "{out}");
        assert!(
            out.contains("+49 1; 2") && out.contains("\"a long folded, note\""),
            "{out}"
        );
        assert!(!out.contains("AAAA"), "{out}");
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Meet\nDTSTART:20261231T090000Z\nATTENDEE;CN=\"A: B\":mailto:a@example.com\nBEGIN:VALARM\nDESCRIPTION:alarm\nEND:VALARM\nEND:VEVENT\nEND:VCALENDAR\n";
        let out = made("a.ics", ics.as_bytes(), "json");
        assert!(out.contains("2026-12-31 09:00:00 UTC"), "{out}");
        assert!(
            out.contains("A: B <a@example.com>") && !out.contains("alarm"),
            "{out}"
        );
        assert!(made("a.ics", ics.as_bytes(), "csv").contains("Meet"));
        assert!(made("a.vcf", vcf.as_bytes(), "json").contains("Müller"));
    }

    #[test]
    fn a_table_becomes_cards_and_comes_back() {
        let long = "é".repeat(100);
        let table = format!(
            "First Name;Last Name;E-mail Address;Notes\nAda;Lovelace;ada@example.com;{long}\n"
        );
        let out = made("a.csv", table.as_bytes(), "vcf");
        assert!(out.lines().all(|l| l.len() <= 75), "{out}");
        let back = made("b.vcf", out.as_bytes(), "csv");
        for piece in ["Ada Lovelace", "ada@example.com", &long] {
            assert!(back.contains(piece), "{back}");
        }
    }

    #[test]
    fn empty_and_unnamed_inputs_are_refused() {
        for (name, to) in [("a.vcf", "csv"), ("a.ics", "json"), ("a.csv", "vcf")] {
            let bench = Bench::new(&[(name, b"x,y\n1,2\n")]);
            assert!(bench.run(to, None).is_err(), "{name}");
        }
    }

    #[test]
    fn folded_lines_take_linear_time() {
        let source = format!(
            "A=\n{}",
            " bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb=\n".repeat(1 << 19)
        );
        let started = std::time::Instant::now();
        assert_eq!(lines(&source).len(), 2);
        assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
    }

    #[test]
    fn no_value_reaches_a_table_as_a_formula() {
        let card = b"BEGIN:VCARD\nFN:=1+1\nTEL:+49 30 1\nNOTE:-5\nEND:VCARD\n";
        let (entries, columns) = read(card, "vcf").expect("card");
        let csv = String::from_utf8(table(&entries, columns).expect("table")).expect("text");
        assert!(csv.contains("'=1+1") && csv.contains("'+49 30 1"), "{csv}");
        assert!(csv.contains(",-5"), "{csv}");
    }
}
