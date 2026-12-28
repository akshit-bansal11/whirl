//! The Filee CLI output the core has to read.
//! The fixtures are recorded from Filee 2.8.0, with the runner paths replaced by `C:\t\`.

use whirl_core::convert::{FormatInfo, Report, menu, parse_progress};

fn report(json: &str) -> Report {
    serde_json::from_str(json).expect("a convert report")
}

fn done(json: &str, converted: u32) -> Report {
    let report = report(json);
    assert_eq!(report.converted, converted);
    assert_eq!((report.skipped, report.failed), (0, 0));
    assert!(report.files.iter().all(|f| f.state == "done"));
    report
}

#[test]
fn formats_of_png() {
    let info: FormatInfo =
        serde_json::from_str(include_str!("fixtures/formats-png.json")).expect("a format");
    assert_eq!((info.id.as_str(), info.category.as_str()), ("png", "image"));
    let labels: Vec<String> = menu(&[info], 1).into_iter().map(|i| i.label).collect();
    assert_eq!(
        labels,
        [
            "JPG",
            "WebP",
            "PDF",
            "AVIF",
            "Half",
            "Strip info",
            "Icon",
            "TIFF"
        ]
    );
}

#[test]
fn merged_pdf_is_listed_on_the_first_file_only() {
    let report = done(include_str!("fixtures/merge.json"), 2);
    assert_eq!(report.files[0].outputs.len(), 1);
    assert!(report.files[1].outputs.is_empty());
}

#[test]
fn single_file_conversions() {
    for json in [
        include_str!("fixtures/to-jpg.json"),
        include_str!("fixtures/half.json"),
        include_str!("fixtures/strip.json"),
    ] {
        assert_eq!(done(json, 1).files[0].outputs.len(), 1);
    }
}

#[test]
fn unknown_preset() {
    let error: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/unknown.json")).expect("an error");
    assert_eq!(error["errorKey"], "cli.unknown_preset");
}

#[test]
fn stderr_has_progress_and_file_events() {
    for (lines, sources) in [
        (include_str!("fixtures/merge.stderr.jsonl"), 2),
        (include_str!("fixtures/to-jpg.stderr.jsonl"), 1),
    ] {
        let progress: Vec<_> = lines.lines().filter_map(parse_progress).collect();
        assert_eq!(progress.len(), sources);
        assert_eq!(lines.lines().count(), sources * 2);
    }
}

#[test]
fn only_progress_events_are_read() {
    let file = include_str!("fixtures/to-jpg.stderr.jsonl")
        .lines()
        .find(|line| line.contains(r#""event":"file""#))
        .expect("a file event");
    assert_eq!(parse_progress(file), None);
    assert_eq!(
        parse_progress(r#"{"event":"later","source":"a","fraction":1}"#),
        None
    );
    assert_eq!(parse_progress(r#"{"event":"later"}"#), None);
}
