//! Every test talks to a server of its own on this PC, and to nothing else. The entries are
//! TEST ENTRIES: their addresses, sizes and checksums are made here.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;

use whirl_core::addons::{Download, Group, Member, RECORD, remove};

use super::*;

const FILE: &[u8] = b"the bytes of a model";

/// What a path answers: the status line and headers after it, and what is sent of the body.
#[derive(Clone)]
struct Answer {
    head: String,
    body: Vec<u8>,
}

fn ok(body: &[u8]) -> Answer {
    said(body.len(), body)
}

/// A 200 that claims `length` bytes and then sends `body` and closes.
fn said(length: usize, body: &[u8]) -> Answer {
    Answer {
        head: format!("200 OK\r\nContent-Length: {length}\r\n"),
        body: body.to_vec(),
    }
}

fn to(location: &str) -> Answer {
    Answer {
        head: format!("302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n"),
        body: Vec::new(),
    }
}

/// The address of a server with these paths. It lives as long as the test program.
fn serve(paths: Vec<(&'static str, Answer)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("port");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let paths: HashMap<&str, Answer> = paths.into_iter().collect();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let path = line.split(' ').nth(1).unwrap_or("").to_owned();
            while reader.read_line(&mut line).is_ok() && !line.ends_with("\r\n\r\n") {}
            let answer = paths.get(path.as_str()).cloned().unwrap_or(Answer {
                head: "404 Not Found\r\nContent-Length: 0\r\n".to_owned(),
                body: Vec::new(),
            });
            let stream = reader.get_mut();
            let head = format!("HTTP/1.1 {}Connection: close\r\n\r\n", answer.head);
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&answer.body);
        }
    });
    address
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn sum(bytes: &[u8]) -> [u8; 32] {
    let mut sum = Sha256::new().expect("hash");
    sum.add(bytes).expect("bytes");
    sum.end().expect("sum")
}

fn entry(id: &'static str, needs: Option<&'static str>, files: Vec<Download>) -> AddOn {
    AddOn {
        id,
        group: Group::Upscaling,
        name: id,
        help: "",
        credit: "",
        needs,
        files: files.leak(),
    }
}

fn pinned(url: String, bytes: &[u8], name: &'static str) -> Download {
    Download {
        source: Source::Pinned {
            url: leak(url),
            size: bytes.len() as u64,
            sha256: sum(bytes),
        },
        keep: Keep::File(name),
    }
}

/// One add-on of one file, `expected`, served by `answer`.
fn one(answer: Answer, expected: &[u8]) -> Vec<AddOn> {
    let server = serve(vec![("/m", answer)]);
    let file = pinned(format!("{server}/m"), expected, "m.bin");
    vec![entry("m", None, vec![file])]
}

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("folder")
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn fails(list: &[AddOn], id: &str, why: &str) {
    let dir = folder();
    let error = get(list, id, dir.path(), Trust::Local, &mut |_, _| {}).expect_err("refused");
    assert_eq!(error.0, why);
    assert_eq!(
        names(dir.path()),
        Vec::<String>::new(),
        "something was left"
    );
}

#[test]
fn a_right_file_is_installed_and_checked() {
    let list = one(ok(FILE), FILE);
    let dir = folder();
    let mut said = Vec::new();
    get(&list, "m", dir.path(), Trust::Local, &mut |done, total| {
        said.push((done, total));
    })
    .expect("installed");
    let total = FILE.len() as u64;
    assert_eq!(said.first(), Some(&(0, total)));
    assert_eq!(said.last(), Some(&(total, total)));
    assert_eq!(
        names(dir.path()),
        [format!("m{RECORD}"), "m.bin".to_owned()]
    );
    assert_eq!(fs::read(dir.path().join("m.bin")).expect("file"), FILE);
    check(&list, "m", dir.path()).expect("checked");
}

#[test]
fn a_wrong_hash_leaves_nothing() {
    let other = b"the bytes of a modeL";
    fails(&one(ok(other), FILE), "m", WRONG);
}

#[test]
fn a_wrong_size_leaves_nothing() {
    fails(&one(ok(&FILE[..5]), FILE), "m", STOPPED);
}

#[test]
fn a_file_too_big_leaves_nothing() {
    let mut big = FILE.to_vec();
    big.push(b'!');
    fails(&one(ok(&big), FILE), "m", TOO_BIG);
}

#[test]
fn a_break_in_the_middle_leaves_nothing() {
    fails(&one(said(FILE.len(), &FILE[..5]), FILE), "m", STOPPED);
}

#[test]
fn no_connection_is_said() {
    let free = TcpListener::bind("127.0.0.1:0")
        .expect("port")
        .local_addr()
        .expect("address");
    let file = pinned(format!("http://{free}/m"), FILE, "m.bin");
    fails(&[entry("m", None, vec![file])], "m", UNREACHED);
}

#[test]
fn a_redirect_to_a_foreign_host_is_refused() {
    // `localhost` is this PC too, but not a host that may be asked.
    fails(&one(to("http://localhost:9/m"), FILE), "m", REFUSED);
    fails(&one(to("https://example.invalid/m"), FILE), "m", REFUSED);
}

#[test]
fn a_redirect_to_the_same_server_is_followed() {
    let server = serve(vec![("/m", to("/there")), ("/there", ok(FILE))]);
    let list = [entry(
        "m",
        None,
        vec![pinned(format!("{server}/m"), FILE, "m.bin")],
    )];
    let dir = folder();
    get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
}

#[test]
fn only_https_to_a_listed_host_is_asked() {
    for url in [
        "http://github.com/a",
        "https://github.com:8443/a",
        "https://github.com.example.invalid/a",
        "https://user@github.com/a",
        "https://127.0.0.1/a",
        "file:///c:/a",
    ] {
        assert!(allowed(url, Trust::Real).is_none(), "{url}");
    }
    for host in HOSTS {
        assert!(allowed(&format!("https://{host}/a"), Trust::Real).is_some());
    }
    // And the certificate checks of Windows are never turned off.
    #[cfg(windows)]
    assert!(!include_str!("winhttp.rs").contains(concat!("SECURITY_", "FLAG")));
}

#[test]
fn a_full_disk_is_said() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let error = receive(&mut &FILE[..], &mut Full, 100, &mut |_| {}).expect_err("full");
    assert_eq!(error.0, FULL);
}

#[test]
fn leftovers_are_swept_before_a_download() {
    let list = one(ok(FILE), FILE);
    let dir = folder();
    fs::write(dir.path().join(format!("old.bin{PART}")), b"half").expect("leftover");
    get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    assert_eq!(names(dir.path()).len(), 2);
}

#[test]
fn a_changed_file_or_a_stranger_library_is_not_used() {
    let list = one(ok(FILE), FILE);
    let dir = folder();
    get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    fs::write(dir.path().join("m.bin"), b"the bytes of a modeL").expect("changed");
    assert_eq!(
        check(&list, "m", dir.path()).expect_err("changed").0,
        MISSING
    );
    fs::write(dir.path().join("m.bin"), FILE).expect("back");
    fs::write(dir.path().join("vcomp140.DLL"), b"x").expect("stranger");
    let error = check(&list, "m", dir.path()).expect_err("stranger");
    assert!(error.0.contains("vcomp140.DLL"), "{}", error.0);
}

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(bytes).expect("bytes");
    }
    zip.finish().expect("zip").into_inner()
}

#[test]
fn an_engine_comes_from_its_zip_with_the_model_and_goes_with_it() {
    let program: &[u8] = b"not really a program";
    let zip = zipped(&[("in/engine.exe", program), ("in/other.txt", b"left out")]);
    let server = serve(vec![("/z", ok(&zip)), ("/m", ok(FILE))]);
    let members = vec![Member {
        path: "in/engine.exe",
        name: "engine.exe",
        size: program.len() as u64,
        sha256: sum(program),
    }];
    let engine = Download {
        source: Source::Pinned {
            url: leak(format!("{server}/z")),
            size: zip.len() as u64,
            sha256: sum(&zip),
        },
        keep: Keep::Unzip(members.leak()),
    };
    let list = [
        entry("engine", None, vec![engine]),
        entry(
            "m",
            Some("engine"),
            vec![pinned(format!("{server}/m"), FILE, "m.bin")],
        ),
    ];
    let dir = folder();
    get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    assert_eq!(
        names(dir.path()),
        [
            format!("engine{RECORD}"),
            "engine.exe".to_owned(),
            format!("m{RECORD}"),
            "m.bin".to_owned(),
        ]
    );
    check(&list, "m", dir.path()).expect("checked");
    remove(dir.path(), &list, "m", &[]).expect("removed");
    assert_eq!(names(dir.path()), Vec::<String>::new());
}

fn hex_of(sum: [u8; 32]) -> String {
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fn newest(sums_for: &[u8]) -> Vec<AddOn> {
    let sums = format!(
        "{}  other.exe\n{}  tool.exe\n",
        "0".repeat(64),
        hex_of(sum(sums_for))
    );
    let server = serve(vec![
        (
            "/r/latest/download/SHA2-256SUMS",
            to("/r/download/2026.01.02/SHA2-256SUMS"),
        ),
        ("/r/download/2026.01.02/SHA2-256SUMS", ok(sums.as_bytes())),
        ("/r/download/2026.01.02/tool.exe", ok(FILE)),
    ]);
    let file = Download {
        source: Source::Latest {
            releases: leak(format!("{server}/r")),
            asset: "tool.exe",
            most: 1000,
            about: 20,
        },
        keep: Keep::File("tool.exe"),
    };
    vec![entry("tool", None, vec![file])]
}

#[test]
fn the_newest_release_is_checked_against_its_own_sums() {
    let list = newest(FILE);
    let dir = folder();
    get(&list, "tool", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    let record = list[0].record(dir.path()).expect("record");
    assert_eq!(record.version, "2026.01.02");
    check(&list, "tool", dir.path()).expect("checked");
    fails(&newest(b"something else"), "tool", WRONG);
}

#[test]
fn an_update_replaces_the_file() {
    let dir = folder();
    fs::write(dir.path().join("m.bin"), b"an older one").expect("old");
    let list = one(ok(FILE), FILE);
    get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    assert_eq!(fs::read(dir.path().join("m.bin")).expect("file"), FILE);
}

#[cfg(windows)]
#[test]
fn an_update_that_meets_a_locked_file_changes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;

    let server = serve(vec![("/a", ok(FILE)), ("/b", ok(FILE))]);
    let list = [entry(
        "m",
        None,
        vec![
            pinned(format!("{server}/a"), FILE, "a.bin"),
            pinned(format!("{server}/b"), FILE, "b.bin"),
        ],
    )];
    let dir = folder();
    for name in ["a.bin", "b.bin", "m.addon.json"] {
        fs::write(dir.path().join(name), b"old").expect("file");
    }
    // Shared with nobody: the second file cannot be moved, after the first one was.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.path().join("b.bin"))
        .expect("open");
    let error = get(&list, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect_err("locked");
    assert_eq!(error.0, IN_USE);
    drop(held);
    assert_eq!(names(dir.path()), ["a.bin", "b.bin", "m.addon.json"]);
    for name in ["a.bin", "b.bin", "m.addon.json"] {
        assert_eq!(fs::read(dir.path().join(name)).expect("file"), b"old");
    }
}

#[cfg(windows)]
#[test]
fn nothing_is_installed_through_a_junction() {
    let list = one(ok(FILE), FILE);
    let dir = folder();
    let real = dir.path().join("real");
    let link = dir.path().join("addons");
    fs::create_dir(&real).expect("folder");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&link, &real])
        .output()
        .expect("mklink");
    assert!(made.status.success(), "no junction");
    let error = get(&list, "m", &link, Trust::Local, &mut |_, _| {}).expect_err("a link");
    assert_eq!(error.0, LINKED);
    assert!(names(&real).is_empty());
}

/// A packed library as Cisco serves it: the file is what is kept, and only the right one.
#[test]
fn a_bzip2_file_is_unpacked_and_checked() {
    let mut packed = bzip2::write::BzEncoder::new(Vec::new(), Default::default());
    packed.write_all(FILE).expect("packed");
    let packed = packed.finish().expect("packed");
    let list = |expected: &[u8]| {
        let server = serve(vec![("/m", ok(&packed))]);
        let mut download = pinned(format!("{server}/m"), &packed, "unused");
        download.keep = Keep::Bunzip2 {
            name: "libm.so.1",
            size: expected.len() as u64,
            sha256: sum(expected),
        };
        [entry("m", None, vec![download])]
    };
    let dir = folder();
    let right = list(FILE);
    get(&right, "m", dir.path(), Trust::Local, &mut |_, _| {}).expect("installed");
    assert_eq!(
        names(dir.path()),
        ["libm.so.1".to_owned(), format!("m{RECORD}")]
    );
    check(&right, "m", dir.path()).expect("checked");
    fails(&list(b"the bytes of a modeL"), "m", WRONG);
}
