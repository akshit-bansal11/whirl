//! What the tests stand in for a system with.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use crate::converter::{Processes, Tree};

/// A system whose hold on a process is only the means to end it.
pub struct Fake;

struct Held(u32);

impl Tree for Held {
    fn end(&self) {
        let pid = self.0.to_string();
        let mut kill = if cfg!(windows) {
            let mut kill = Command::new("taskkill");
            kill.args(["/F", "/T", "/PID"]);
            kill
        } else {
            let mut kill = Command::new("kill");
            kill.arg("-9");
            kill
        };
        // One that has ended already is what was wanted.
        let _ = kill.arg(pid).output();
    }

    fn out_of_memory(&self) -> bool {
        false
    }
}

impl Processes for Fake {
    fn hold(&self, child: &Child, _: u64) -> Option<Box<dyn Tree>> {
        Some(Box::new(Held(child.id())))
    }

    fn physical_memory(&self) -> u64 {
        0
    }

    fn running(&self, _: u32) -> bool {
        false
    }
}

/// A temp folder that is removed with its contents.
pub struct Temp(PathBuf);

impl Temp {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("whirl-app-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).expect("write");
        path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        // Left for the runner to clear if something still holds it.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A stand-in program, as a batch file and as a shell script. Like the converter it reads its
/// settings before it does anything.
pub fn fake(dir: &Temp, windows: &str, unix: &str) -> PathBuf {
    if cfg!(windows) {
        let script = format!("@echo off\r\nset /p settings=\r\n{windows}\r\n");
        return dir.file("fake.cmd", script.as_bytes());
    }
    let source = dir.file(
        "fake.src",
        format!("#!/bin/sh\nread settings\n{unix}\n").as_bytes(),
    );
    // `cp` writes the script, so that this process never holds it open for writing: a program
    // another test starts meanwhile would inherit that, and Linux then refuses to run it.
    let script = dir.path().join("fake.sh");
    let copied = Command::new("cp").arg(source).arg(&script).status();
    assert!(copied.is_ok_and(|status| status.success()), "cp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("mode");
    }
    script
}
