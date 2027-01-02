use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::*;
use crate::testing::Bench;

fn context<'a>(
    out: &'a Path,
    cancel: &'a AtomicBool,
    alive: &'a dyn Fn(),
    beaten: &'a Cell<Option<Instant>>,
) -> Ctx<'a> {
    Ctx {
        out,
        limits: crate::LIMITS,
        cancel,
        report: &|_| {},
        alive,
        beaten,
        note: &|_| {},
    }
}

#[test]
fn a_long_archive_shows_that_it_is_alive_and_can_be_cancelled() {
    let bench = Bench::new(&[("a.txt", b"some text to pack")]);
    for to in ["zip", "tar", "tar.gz", "tar.xz", "tar.zst", "7z"] {
        let target = bench.out.join(format!("x.{to}"));
        let beats = Cell::new(0);
        let alive = || beats.set(beats.get() + 1);
        let (cancel, beaten) = (AtomicBool::new(false), Cell::new(None));
        let ctx = context(&bench.out, &cancel, &alive, &beaten);
        let count = create(&ctx, &bench.inputs, to, "normal", &target).expect(to);
        assert!(beats.get() > 0, "{to}: nothing while writing");
        beats.set(0);
        beaten.set(None);
        verify(&ctx, &target, to, count).expect(to);
        assert!(beats.get() > 0, "{to}: nothing while checking");
        cancel.store(true, Ordering::Relaxed);
        let error = verify(&ctx, &target, to, count).expect_err(to);
        assert_eq!(error.0, "Conversion cancelled", "{to}");
        let other = bench.out.join(format!("y.{to}"));
        let error = create(&ctx, &bench.inputs, to, "normal", &other).expect_err(to);
        assert_eq!(error.0, "Conversion cancelled", "{to}");
    }
}

fn unpack(bench: &Bench, source: &Path) -> PathBuf {
    let again = Bench::new(&[(
        &source.file_name().unwrap().to_string_lossy(),
        &fs::read(source).unwrap(),
    )]);
    let out = again.run("extract", None).expect("extract");
    let kept = bench.out.join("unpacked");
    fs::create_dir_all(&kept).unwrap();
    for name in ["a.txt", "ü Ω.txt"] {
        let found: Vec<_> = fs::read_dir(&out[0])
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        fs::copy(out[0].join(name), kept.join(name))
            .unwrap_or_else(|_| panic!("{name} from {source:?}: {found:?}"));
    }
    kept
}

#[test]
fn files_go_into_every_archive_and_come_out_again() {
    let samples: [(&str, &[u8]); 2] = [("a.txt", b"one"), ("ü Ω.txt", b"two")];
    for to in ["zip", "7z"] {
        let bench = Bench::new(&samples);
        let out = bench.run(to, None).expect(to);
        let kept = unpack(&bench, &out[0]);
        assert_eq!(fs::read(kept.join("ü Ω.txt")).unwrap(), b"two", "{to}");
        // And from one archive into each of the others.
        let bytes = fs::read(&out[0]).unwrap();
        for other in ["zip", "7z", "tar", "tar.gz", "tar.xz", "tar.zst"] {
            if other == to {
                continue;
            }
            let again = Bench::new(&[(&format!("x.{to}"), &bytes)]);
            let out = again.run(other, None).expect(other);
            unpack(&again, &out[0]);
        }
    }
}

/// An `mtree` list names files for `tar.exe` to read. The first half shows what the runner's
/// `tar.exe` does with one; the second that none of it reaches an output.
#[cfg(windows)]
#[test]
fn a_list_in_disguise_reads_no_file() {
    const SECRET: &str = "planted-secret-7f3a";
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret.txt");
    fs::write(&secret, SECRET).unwrap();
    let local = secret.to_string_lossy().replace('\\', "/");
    let (drive, rest) = local.split_once(":/").unwrap();
    let unc = format!("//localhost/{drive}$/{rest}");
    let holds = |bytes: &[u8]| bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes());

    for path in [&local, &unc] {
        let list = format!("#mtree\n./taken.txt type=file content={path}\n");
        let in_iso = |text: &str| {
            let mut iso = text.as_bytes().to_vec();
            iso.resize(ISO_SYSTEM_AREA + 1, b'\n');
            iso.extend_from_slice(b"CD001");
            iso
        };
        let iso = in_iso(&list);
        // Other bytes ahead of the list.
        let late = format!("leading junk\n\n{list}");
        // With a true signature in front of the list, too.
        let after = |signature: &[u8]| [signature, b"\n", list.as_bytes()].concat();
        let samples = [
            ("a.rar", list.clone().into_bytes()),
            ("a.7z", list.clone().into_bytes()),
            ("a.cab", list.clone().into_bytes()),
            ("a.iso", list.clone().into_bytes()),
            ("b.iso", iso),
            ("d.rar", late.clone().into_bytes()),
            ("d.7z", late.clone().into_bytes()),
            ("d.cab", late.clone().into_bytes()),
            ("d.iso", late.clone().into_bytes()),
            ("e.iso", in_iso(&late)),
            ("b.rar", after(b"Rar!\x1a\x07\0")),
            ("c.rar", after(b"Rar!\x1a\x07\x01\0")),
            ("b.7z", after(b"7z\xbc\xaf\x27\x1c")),
            ("b.cab", after(b"MSCF\0\0\0\0")),
        ];
        for (name, bytes) in &samples {
            let file = dir.path().join(name);
            fs::write(&file, bytes).unwrap();
            let raw = tar_exe()
                .unwrap()
                .args(["--format=pax", "-cf", "-", "@-"])
                .stdin(File::open(&file).unwrap())
                .output()
                .unwrap();
            println!(
                "tar.exe unguarded, {name}, unc={}: exit {:?}, secret read: {}",
                path == &unc,
                raw.status.code(),
                holds(&raw.stdout)
            );
            for to in ["extract", "zip", "tar"] {
                if name.ends_with(to) {
                    continue;
                }
                let bench = Bench::new(&[(name, bytes)]);
                assert!(bench.run(to, None).is_err(), "{name} {to} {path}");
                assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0, "{name} {to}");
            }
        }
    }
}

fn extracted(name: &str, bytes: &[u8]) -> (Bench, Result<Vec<PathBuf>, Error>) {
    let bench = Bench::new(&[(name, bytes)]);
    let out = bench.run("extract", None);
    (bench, out)
}

fn tarred(kind: tar::EntryType, name: &str, to: Option<&mut tar::Builder<Vec<u8>>>) -> Vec<u8> {
    let mut own = tar::Builder::new(Vec::new());
    let tar = to.unwrap_or(&mut own);
    let mut header = tar::Header::new_ustar();
    header.set_entry_type(kind);
    header.set_size(0);
    header.set_mode(0o644);
    if kind.is_symlink() {
        header.set_link_name("elsewhere").unwrap();
    }
    tar.append_data(&mut header, name, io::empty()).unwrap();
    own.into_inner().unwrap()
}

#[cfg(windows)]
#[test]
fn the_note_of_where_it_came_from_goes_along() {
    const NOTE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";
    let zip = super::super::pack::pack(&[("in/a.txt", b"x")]).unwrap();
    for to in ["extract", "tar"] {
        let bench = Bench::new(&[("a.zip", &zip)]);
        fs::write(with_stream(&bench.inputs[0]), NOTE).unwrap();
        let out = bench.run(to, None).unwrap();
        let file = if to == "extract" {
            out[0].join("in").join("a.txt")
        } else {
            out[0].clone()
        };
        assert_eq!(read_mark(&file).unwrap().as_deref(), Some(NOTE), "{to}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_quarantine_goes_along() {
    const NOTE: &[u8] = b"0081;00000000;Safari;";
    let zip = super::super::pack::pack(&[("In.app/a.txt", b"x")]).unwrap();
    for (to, note) in [
        ("extract", Some(NOTE)),
        ("tar", Some(NOTE)),
        ("extract", None),
        ("tar", None),
    ] {
        let bench = Bench::new(&[("a.zip", &zip)]);
        mark(&bench.inputs[0], note).unwrap();
        let out = bench.run(to, None).unwrap();
        let mut all = vec![out[0].clone()];
        if to == "extract" {
            all.push(out[0].join("In.app"));
            all.push(out[0].join("In.app").join("a.txt"));
        }
        for path in all {
            assert_eq!(read_mark(&path).unwrap().as_deref(), note, "{to} {path:?}");
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn one_marked_file_of_several_marks_the_result() {
    const NOTE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";
    let png = {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[1, 2, 3, 255]).unwrap();
        writer.finish().unwrap();
        out
    };
    for (to, option, carries) in [
        ("zip", None, true),
        ("pdf", Some("one"), true),
        ("join", None, false),
    ] {
        for note in [Some(NOTE), None] {
            let bench = Bench::new(&[("a.png", &png), ("b.png", &png)]);
            mark(&bench.inputs[1], note).unwrap();
            let out = bench.run(to, option).unwrap();
            let expected = note.filter(|_| carries);
            assert_eq!(read_mark(&out[0]).unwrap().as_deref(), expected, "{to}");
        }
    }
    // Data and sheets whose usual program can run something from them.
    let sheet = Bench::new(&[("a.csv", b"a,b\n1,2\n")]);
    let xlsx = std::fs::read(&sheet.run("xlsx", None).unwrap()[0]).unwrap();
    for (name, bytes, to) in [
        ("a.json", &br#"{"a":1}"#[..], "xml"),
        ("a.xlsx", &xlsx[..], "csv"),
    ] {
        let bench = Bench::new(&[(name, bytes)]);
        mark(&bench.inputs[0], Some(NOTE)).unwrap();
        let out = bench.run(to, None).unwrap();
        assert_eq!(read_mark(&out[0]).unwrap().as_deref(), Some(NOTE), "{to}");
    }
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("a").join("b");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("c.txt"), b"x").unwrap();
    let folder = [dir.path().join("a")];
    assert_eq!(mark_of(&folder).unwrap(), None);
    mark(&deep.join("c.txt"), Some(NOTE)).unwrap();
    assert_eq!(mark_of(&folder).unwrap().as_deref(), Some(NOTE));
}

#[cfg(target_os = "macos")]
#[test]
fn an_approval_never_passes_on() {
    const APPROVED_ONE: &[u8] = b"00c1;00000000;a;";
    const NEW_ONE: &[u8] = b"0081;00000000;b;";
    let dir = tempfile::tempdir().unwrap();
    let two = [dir.path().join("a"), dir.path().join("b")];
    for (path, note) in two.iter().zip([APPROVED_ONE, NEW_ONE]) {
        fs::write(path, b"x").unwrap();
        mark(path, Some(note)).unwrap();
    }
    assert_eq!(mark_of(&two).unwrap().as_deref(), Some(NEW_ONE));
    let one = mark_of(&two[..1]).unwrap();
    assert_eq!(one.as_deref(), Some(&b"0081;00000000;a;"[..]));
}

#[test]
fn every_member_is_read_and_checked() {
    // Two zstd frames after one another are one file.
    let mut two = compress_to_vec(&b"one "[..], CompressionLevel::Fastest);
    two.extend(compress_to_vec(&b"two"[..], CompressionLevel::Fastest));
    let (_bench, out) = extracted("n.zst", &two);
    assert_eq!(fs::read(out.unwrap()[0].join("n")).unwrap(), b"one two");
    // A wrong checksum behind the end mark of the TAR inside.
    let inner = tarred(tar::EntryType::Regular, "a", None);
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&inner).unwrap();
    let mut packed = gz.finish().unwrap();
    let at = packed.len() - 8;
    packed[at] ^= 1;
    assert!(extracted("x.tar.gz", &packed).1.is_err());
}

#[test]
fn a_huge_xz_dictionary_is_refused() {
    let mut xz = XzWriter::new(Vec::new(), XzOptions::with_preset(0)).unwrap();
    xz.write_all(b"x").unwrap();
    let mut packed = xz.finish().unwrap();
    // The block header: size, flags, filter, length of its setting, the dictionary, a CRC.
    let end = 12 + (usize::from(packed[12]) + 1) * 4;
    assert_eq!(packed[14], 0x21);
    packed[16] = 40;
    let mut crc = flate2::Crc::new();
    crc.update(&packed[12..end - 4]);
    packed[end - 4..end].copy_from_slice(&crc.sum().to_le_bytes());
    assert!(extracted("n.xz", &packed).1.is_err());
}

#[test]
fn long_name_records_are_measured_first() {
    let mut tar = tar::Builder::new(Vec::new());
    tar.append_pax_extensions([("comment", vec![b'x'; 2 << 20].as_slice())])
        .unwrap();
    tarred(tar::EntryType::Regular, "a", Some(&mut tar));
    assert!(extracted("a.tar", &tar.into_inner().unwrap()).1.is_err());
    // A long name of a usual size still works.
    let name = "n".repeat(150);
    let mut tar = tar::Builder::new(Vec::new());
    tar.append_pax_extensions([("path", name.as_bytes())])
        .unwrap();
    tarred(tar::EntryType::Regular, "short", Some(&mut tar));
    let (_bench, out) = extracted("b.tar", &tar.into_inner().unwrap());
    assert!(out.unwrap()[0].join(&name).is_file());
}

#[test]
fn links_are_counted_and_an_empty_result_is_an_error() {
    let mut tar = tar::Builder::new(Vec::new());
    tarred(tar::EntryType::Regular, "a", Some(&mut tar));
    tarred(tar::EntryType::Symlink, "b", Some(&mut tar));
    let bytes = tar.into_inner().unwrap();
    let bench = Bench::new(&[("a.tar", &bytes)]);
    let events = std::cell::RefCell::new(String::new());
    crate::run(
        "extract",
        None,
        &bench.inputs,
        &bench.out,
        &bench.values,
        &|line| events.borrow_mut().push_str(&line),
    )
    .unwrap();
    assert!(events.borrow().contains("1 link left out"));
    let only = tarred(tar::EntryType::Symlink, "b", None);
    let (bench, out) = extracted("b.tar", &only);
    assert!(out.is_err());
    assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0);
}

#[test]
fn deep_and_superscript_device_names_are_refused() {
    assert!(safe_name(&"a/".repeat(64)).is_ok());
    assert!(safe_name(&"a/".repeat(65)).is_err());
    for name in ["COM\u{b9}", "lpt\u{b3}.txt"] {
        assert!(safe_name(name).is_err(), "{name}");
    }
}

#[test]
fn a_cut_archive_does_not_pass_the_second_look() {
    let bench = Bench::new(&[("a.txt", b"some text to pack")]);
    let cancel = AtomicBool::new(false);
    let beaten = Cell::new(None);
    let ctx = context(&bench.out, &cancel, &|| {}, &beaten);
    for to in ["zip", "tar.gz", "tar.xz", "tar.zst", "7z"] {
        let target = bench.out.join(format!("x.{to}"));
        let count = create(&ctx, &bench.inputs, to, "normal", &target).unwrap();
        verify(&ctx, &target, to, count).unwrap();
        let whole = fs::read(&target).unwrap();
        // tar.exe fills the end of what it writes with zeros; the cut is into what stands before.
        let used = whole.iter().rposition(|b| *b != 0).unwrap() + 1;
        fs::write(&target, &whole[..used / 2]).unwrap();
        assert!(verify(&ctx, &target, to, count).is_err(), "{to}");
    }
}

#[test]
fn unsafe_names_are_refused() {
    for name in [
        "../x",
        "a/../../x",
        "/x",
        "C:/x",
        "C:x",
        "a:stream",
        "CON",
        "com1.txt",
        "a./b",
        "..\\x",
    ] {
        assert!(safe_name(name).is_err(), "{name}");
    }
    assert_eq!(
        safe_name("./a/b.txt").unwrap(),
        Path::new("a").join("b.txt")
    );
}

#[test]
fn hostile_and_broken_archives_leave_nothing() {
    let zip = super::super::pack::pack(&[("../evil.txt", b"x")]).unwrap();
    for (name, bytes) in [
        ("bad.zip", zip.as_slice()),
        ("broken.zip", b"PK\x03\x04".as_slice()),
        ("broken.7z", b"7z\xbc\xaf\x27\x1c....".as_slice()),
    ] {
        let bench = Bench::new(&[(name, bytes)]);
        assert!(bench.run("extract", None).is_err(), "{name}");
        assert_eq!(fs::read_dir(&bench.out).unwrap().count(), 0, "{name}");
    }
}
