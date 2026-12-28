//! The Filee CLI output the core has to read.
//! The `*.assumed.json` fixtures are written from the Filee source, not recorded from a run.

use whirl_core::convert::{menu, FormatInfo, Report};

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
    let info: FormatInfo = serde_json::from_str(include_str!("fixtures/formats-png.assumed.json"))
        .expect("a format");
    assert_eq!((info.id.as_str(), info.category.as_str()), ("png", "image"));
    assert!(!menu(&[info], 1).is_empty());
}

#[test]
fn merged_pdf_is_listed_on_the_first_file_only() {
    let report = done(include_str!("fixtures/merge.assumed.json"), 2);
    assert_eq!(report.files[0].outputs.len(), 1);
    assert!(report.files[1].outputs.is_empty());
}

#[test]
fn single_file_conversions() {
    for json in [
        include_str!("fixtures/to-jpg.assumed.json"),
        include_str!("fixtures/half.assumed.json"),
        include_str!("fixtures/strip.assumed.json"),
    ] {
        assert_eq!(done(json, 1).files[0].outputs.len(), 1);
    }
}

#[test]
fn unknown_preset() {
    let error: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/unknown.assumed.json")).expect("an error");
    assert_eq!(error["errorKey"], "cli.unknown_preset");
}
