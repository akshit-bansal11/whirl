use super::*;

#[cfg(unix)]
#[test]
fn a_folder_moves_without_the_flag_and_replaces_nothing() {
    let root = std::env::temp_dir().join(format!("whirl-move-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (from, to) = (root.join("from"), root.join("to"));
    fs::create_dir_all(from.join("inner")).expect("folder");
    fs::write(from.join("inner").join("a"), "a").expect("file");
    fs::create_dir(&to).expect("folder");
    let taken = move_unflagged(&from, &to).expect_err("the name is taken");
    assert_eq!(taken.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(from.join("inner").join("a").is_file());
    let free = root.join("free");
    move_unflagged(&from, &free).expect("moved");
    assert!(!from.exists());
    let moved = fs::read_to_string(free.join("inner").join("a"));
    assert_eq!(moved.expect("there"), "a");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_obj_names_its_materials_by_their_final_name() {
    let root = std::env::temp_dir().join(format!("whirl-obj-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("folder");
    let (obj, mtl) = (root.join("a (2).obj"), root.join("a (2).mtl"));
    fs::write(&obj, "mtllib a.mtl\nv 0 0 0\n").expect("file");
    let made = root.join("made");
    let (first, second) = (made.join("a.obj"), made.join("a.mtl"));
    relink(&[(&first, obj.clone()), (&second, mtl)]);
    let text = fs::read_to_string(&obj).expect("there");
    assert_eq!(text, "mtllib a (2).mtl\nv 0 0 0\n");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_line_that_is_not_utf8_does_not_stop_the_reader() {
    let mut got = Vec::new();
    each_line(&b"one\r\n\xff odd\nthree"[..], |line| {
        got.push(line);
        true
    });
    assert_eq!(got, ["one", "\u{fffd} odd", "three"]);
}

#[test]
fn only_a_stall_ends_a_run_and_sleep_is_not_one() {
    let limit = Watch::new(0).silent;
    assert_eq!(limit, Duration::from_secs(10 * 60));
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    // 7 hours asleep: nothing was looked at, then the next look comes.
    let mut stall = Stall::new(start);
    assert!(!stall.over(at(1), limit));
    assert!(!stall.over(at(7 * 3600), limit));
    // 8 hours of work that advances.
    let mut stall = Stall::new(start);
    for second in 1..=8 * 3600 {
        if second % 30 == 0 {
            stall.event(at(second));
        }
        assert!(!stall.over(at(second), limit), "{second}");
    }
    // Stuck: 10 minutes pass with nothing new.
    let mut stall = Stall::new(start);
    for second in 1..=600 {
        assert!(!stall.over(at(second), limit), "{second}");
    }
    assert!(stall.over(at(601), limit));
    // A line read right after waking does not buy the hours slept.
    let mut stall = Stall::new(start);
    stall.event(at(7 * 3600));
    assert!(!stall.over(at(7 * 3600), limit));
    for second in 1..=600 {
        assert!(!stall.over(at(7 * 3600 + second), limit), "{second}");
    }
    assert!(stall.over(at(7 * 3600 + 601), limit));
}

/// A system without the parts only a real one has: nothing is held, and nothing is binned.
#[cfg(unix)]
struct Fake(PathBuf);

#[cfg(unix)]
impl Tree for Fake {
    fn end(&self) {}
    fn out_of_memory(&self) -> bool {
        false
    }
}

#[cfg(unix)]
impl Processes for Fake {
    fn hold(&self, _: &Child, _: u64) -> Option<Box<dyn Tree>> {
        Some(Box::new(Fake(PathBuf::new())))
    }
    fn physical_memory(&self) -> u64 {
        0
    }
    fn running(&self, _: u32) -> bool {
        false
    }
}

#[cfg(unix)]
impl Files for Fake {
    fn move_new(&self, from: &Path, to_dir: &Path, name: &str) -> Result<PathBuf, String> {
        let target = to_dir.join(name);
        fs::rename(from, &target).map_err(|e| e.to_string())?;
        Ok(target)
    }
    fn recycle(&self, folder: &Path) -> bool {
        fs::remove_dir_all(folder).is_ok()
    }
    fn records(&self) -> Option<PathBuf> {
        Some(self.0.join("records"))
    }
}

#[cfg(unix)]
#[test]
fn a_conversion_lands_beside_its_file_and_leftovers_are_swept() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("whirl-app-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("dir");
    let exe = dir.join("fake.sh");
    // The fifth argument of a run is the output folder.
    let script = "#!/bin/sh\nread settings\necho new > \"$5/a.jpg\"\n\
        echo \"{\\\"event\\\":\\\"file\\\",\\\"source\\\":\\\"a\\\",\\\"state\\\":\\\"done\\\",\
        \\\"outputs\\\":[\\\"$5/a.jpg\\\"]}\" 1>&2\n";
    fs::write(&exe, script).expect("script");
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).expect("mode");
    let source = dir.join("a.png");
    fs::write(&source, b"source").expect("source");
    let system = Fake(dir.clone());
    let op = ConvertOp {
        to: "jpg".to_string(),
        ..ConvertOp::default()
    };
    let go = AtomicBool::new(false);
    let outcome = run_conversion(
        &system,
        &exe,
        &op,
        std::slice::from_ref(&source),
        &Map::new(),
        &go,
        &mut |_| {},
    );
    assert_eq!((outcome.failed, outcome.created.len()), (0, 1));
    assert_eq!(outcome.leftover, None);
    assert_eq!(fs::read(&source).expect("read"), b"source");
    assert!(dir.join("a.jpg").is_file());

    // What a run that never cleaned up left is taken at the next start.
    let (staging, _) = create_staging(&system, &dir).expect("staging");
    assert_eq!(sweep(&system, &dir.join("records")), 1);
    assert!(!staging.exists());
    fs::remove_dir_all(&dir).expect("cleanup");
}
