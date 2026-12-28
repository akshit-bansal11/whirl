//! The checks every conversion test makes: the inputs are unchanged, nothing appears outside the
//! output folder, and every output opens again.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tempfile::TempDir;

use crate::{Error, Kind};

pub(crate) struct Bench {
    dir: TempDir,
    pub inputs: Vec<PathBuf>,
    pub out: PathBuf,
    pub values: Map<String, Value>,
}

/// Every file under `dir` except those under `skip`, with its bytes.
fn snapshot(dir: &Path, skip: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(dir).expect("folder").flatten() {
        let path = entry.path();
        if path == skip {
        } else if path.is_dir() {
            all.extend(snapshot(&path, skip));
        } else {
            let bytes = fs::read(&path).expect("file");
            all.insert(path, bytes);
        }
    }
    all
}

impl Bench {
    /// A new folder holding these samples, and an empty output folder inside it.
    pub fn new(samples: &[(&str, &[u8])]) -> Bench {
        let dir = tempfile::tempdir().expect("temporary folder");
        let inputs = samples
            .iter()
            .map(|(name, bytes)| {
                let path = dir.path().join(name);
                fs::write(&path, bytes).expect("sample");
                path
            })
            .collect();
        let out = dir.path().join("out");
        fs::create_dir(&out).expect("output folder");
        Bench {
            dir,
            inputs,
            out,
            values: Map::new(),
        }
    }

    /// Runs one offer on all samples and checks what was left behind. Returns the outputs.
    pub fn run(&self, to: &str, option: Option<&str>) -> Result<Vec<PathBuf>, Error> {
        let before = snapshot(self.dir.path(), &self.out);
        let events = std::cell::RefCell::new(Vec::new());
        let result = crate::run(
            to,
            option,
            &self.inputs,
            &self.out,
            &self.values,
            &|line| events.borrow_mut().push(line),
        );
        assert_eq!(
            snapshot(self.dir.path(), &self.out),
            before,
            "an input changed, or something was written outside the output folder"
        );
        let mut outputs = Vec::new();
        for line in events.into_inner() {
            let event: Value = serde_json::from_str(&line).expect("event JSON");
            for output in event["outputs"].as_array().into_iter().flatten() {
                outputs.push(PathBuf::from(output.as_str().expect("path")));
            }
        }
        for output in &outputs {
            assert_eq!(output.parent(), Some(self.out.as_path()));
            reopen(output);
        }
        result.map(|()| outputs)
    }
}

/// Opens an output with a reader of its kind. A family adds its kinds here, or checks in its own
/// tests; a kind without a reader must at least not be empty.
fn reopen(path: &Path) {
    if path.is_dir() {
        return;
    }
    let bytes = fs::read(path).expect("output");
    match Kind::of(path).ext() {
        "json" => {
            serde_json::from_slice::<Value>(&bytes).expect("output JSON");
        }
        _ => assert!(!bytes.is_empty(), "empty output"),
    }
}
