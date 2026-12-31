//! Each form of app target, and a website served by the test itself. Nothing here leaves the PC.

use std::io::{Cursor, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::shell::{APPEXECLINK, Disk, Found, Look, Pc, Shortcut, alias_id, is_unc, resolve};
use super::*;

fn png(side: u32) -> Vec<u8> {
    png_of(&Img::new(side, side, [200, 30, 30, 255])).unwrap()
}

fn size_of_png(file: &[u8]) -> (u32, u32) {
    let number = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
    assert!(file.starts_with(b"\x89PNG"));
    (number(16), number(20))
}

/// A server on `ip` that keeps every request and answers by path.
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new(ip: [u8; 4], answer: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::from(ip), 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (kept, answer) = (seen.clone(), Arc::new(answer));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (kept, answer) = (kept.clone(), answer.clone());
                thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while !request.ends_with(b"\r\n\r\n")
                        && stream.read(&mut byte).is_ok_and(|n| n > 0)
                    {
                        request.push(byte[0]);
                    }
                    if request.is_empty() {
                        return;
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                    kept.lock().unwrap().push(request);
                    let _ = stream.write_all(&answer(&path));
                });
            }
        });
        Self { port, seen }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn paths(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .map(|r| r.split(' ').nth(1).unwrap_or_default().to_owned())
            .collect()
    }
}

fn reply(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn ok(body: &[u8]) -> Vec<u8> {
    reply("200 OK", "", body)
}

fn not_found() -> Vec<u8> {
    reply("404 Not Found", "", b"")
}

/// The test server's own address counts as public, `127.0.0.2` as one of the local network.
fn pretend(ip: IpAddr) -> bool {
    ip == IpAddr::from([127, 0, 0, 1])
}

fn fetch(url: &str) -> Result<Img, Error> {
    web::icon(url, pretend)
}

fn message(result: Result<Img, Error>) -> String {
    match result {
        Ok(_) => panic!("an error was expected"),
        Err(error) => error.0,
    }
}

#[test]
fn a_relative_link_and_a_base_are_followed() {
    let server = Server::new([127, 0, 0, 1], |path| match path {
        "/a/page" => ok(br#"<base href="/b/"><link rel=icon href="i.png">"#),
        "/b/i.png" => ok(&png(32)),
        _ => not_found(),
    });
    let img = fetch(&server.url("/a/page?secret=1#frag")).unwrap();
    assert_eq!(img.w, 32);
    // The query of the typed address is never sent.
    assert_eq!(server.paths(), ["/a/page", "/b/i.png"]);
}

#[test]
fn a_page_without_links_gives_the_favicon_whatever_its_type() {
    let server = Server::new([127, 0, 0, 1], |path| match path {
        "/favicon.ico" => reply("200 OK", "Content-Type: text/plain\r\n", &png(16)),
        _ => ok(b"<html></html>"),
    });
    assert_eq!(fetch(&server.url("/")).unwrap().w, 16);
}

#[test]
fn a_site_without_an_icon_or_with_another_kind_of_file_says_so() {
    let none = Server::new([127, 0, 0, 1], |path| match path {
        "/" => ok(b"<html></html>"),
        _ => not_found(),
    });
    assert_eq!(
        message(fetch(&none.url("/"))),
        "The site has no icon that can be used"
    );
    let html = Server::new([127, 0, 0, 1], |_| {
        reply(
            "200 OK",
            "Content-Type: image/png\r\n",
            b"<html>not a picture</html>",
        )
    });
    assert!(fetch(&html.url("/")).is_err());
}

#[test]
fn an_oversized_icon_is_refused() {
    let server = Server::new([127, 0, 0, 1], |path| match path {
        "/favicon.ico" => ok(&[png(16), vec![0; 1 << 20]].concat()),
        _ => ok(b""),
    });
    assert_eq!(message(fetch(&server.url("/"))), "The icon is too large");
}

#[test]
fn a_redirect_loop_ends_after_five() {
    let server = Server::new([127, 0, 0, 1], |_| {
        reply("302 Found", "Location: /again\r\n", b"")
    });
    assert!(fetch(&server.url("/")).is_err());
    // Six for the page and six for the favicon.
    assert_eq!(server.paths().len(), 12);
}

#[test]
fn a_public_site_may_not_send_to_the_local_network() {
    for icon in [false, true] {
        let inside = Server::new([127, 0, 0, 2], |_| ok(&png(16)));
        let target = format!("http://127.0.0.2:{}/secret", inside.port);
        let server = Server::new([127, 0, 0, 1], move |path| {
            if icon && path == "/" {
                ok(format!("<link rel=icon href=\"{target}\">").as_bytes())
            } else if icon {
                not_found()
            } else {
                reply("302 Found", &format!("Location: {target}\r\n"), b"")
            }
        });
        assert!(fetch(&server.url("/")).is_err());
        // Nothing was sent there, not even the request line.
        assert_eq!(inside.paths(), Vec::<String>::new(), "icon link: {icon}");
    }
}

#[test]
fn a_local_site_uses_only_its_own_host() {
    let other = Server::new([127, 0, 0, 2], |_| ok(&png(16)));
    let target = format!("http://127.0.0.2:{}/i.png", other.port);
    let server = Server::new([127, 0, 0, 1], move |path| match path {
        "/" => ok(format!("<link rel=icon href=\"{target}\">").as_bytes()),
        "/favicon.ico" => ok(&png(48)),
        _ => not_found(),
    });
    // With the real check the test server is a local one.
    assert_eq!(web::icon(&server.url("/"), web::is_public).unwrap().w, 48);
    assert_eq!(other.paths(), Vec::<String>::new());
}

#[test]
fn no_logon_cookie_or_referrer_is_ever_sent() {
    let server = Server::new([127, 0, 0, 1], |_| {
        reply(
            "401 Unauthorized",
            "WWW-Authenticate: NTLM\r\nWWW-Authenticate: Negotiate\r\nSet-Cookie: a=1\r\n",
            b"",
        )
    });
    assert!(fetch(&server.url("/")).is_err());
    let seen = server.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    for request in seen.iter() {
        let lower = request.to_ascii_lowercase();
        for header in ["authorization:", "cookie:", "referer:"] {
            assert!(!lower.contains(header), "{header}");
        }
        assert!(request.contains("User-Agent: Whirl\r\n"));
    }
}

#[test]
fn a_slow_server_is_given_up_on() {
    let server = Server::new([127, 0, 0, 1], |_| {
        thread::sleep(Duration::from_secs(30));
        not_found()
    });
    let ask = format!("{{\"site\":\"{}\"}}\n", server.url("/"));
    let started = std::time::Instant::now();
    assert!(run(Cursor::new(ask)).is_err());
    assert!(started.elapsed() < Duration::from_secs(12));
}

#[test]
fn a_site_icon_comes_out_as_a_png_of_the_one_size() {
    let server = Server::new([127, 0, 0, 1], |path| match path {
        "/favicon.ico" => ok(&png(300)),
        _ => ok(br#"<link rel=icon type="image/svg+xml" href=/i.svg>"#),
    });
    let ask = format!("{{\"site\":\"{}\"}}\n", server.url("/"));
    let out = run(Cursor::new(ask)).unwrap();
    assert_eq!(size_of_png(&out), (96, 96));
    assert!(out.len() <= 64 << 10);
    assert_eq!(server.paths(), ["/", "/i.svg", "/favicon.ico"]);
}

#[test]
fn a_picked_picture_keeps_its_shape_and_other_files_are_refused() {
    let wide = png_of(&Img::new(200, 100, [0, 200, 0, 255])).unwrap();
    let mut input = b"{\"picture\":null}\n".to_vec();
    input.extend_from_slice(&wide);
    let out = run(Cursor::new(input)).unwrap();
    assert_eq!(size_of_png(&out), (96, 96));
    let (img, _) = system::decode(&out, false, MAX_PIXELS).unwrap();
    assert_eq!((img.get(48, 10)[3], img.get(48, 48)[3]), (0, 255));
    let refused = run(Cursor::new(b"{\"picture\":null}\n<svg/>".to_vec()));
    assert_eq!(
        refused.unwrap_err().0,
        "Pick a PNG, JPG, ICO or WEBP picture"
    );
}

fn file_of(target: &str) -> PathBuf {
    match resolve(&Pc, target) {
        Ok(Found::Icon(path, _)) => path,
        other => panic!("{target}: {:?}", other.map_err(|e| e.0)),
    }
}

fn folder() -> Found {
    Found::Kind {
        folder: true,
        ext: String::new(),
    }
}

#[test]
fn every_form_of_app_target_is_resolved() {
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let notepad = system.join("System32").join("notepad.exe");
    let same = |a: PathBuf| {
        assert!(
            a.to_string_lossy()
                .eq_ignore_ascii_case(&notepad.to_string_lossy()),
            "{a:?}"
        )
    };
    same(file_of("notepad.exe"));
    same(file_of("notepad"));
    same(file_of(notepad.to_str().unwrap()));
    same(file_of(&format!("\"{}\"", notepad.display())));
    // App Paths.
    assert!(file_of("msedge.exe").ends_with("msedge.exe"));
    assert!(file_of("explorer.exe").is_file());
    assert_eq!(resolve(&Pc, system.to_str().unwrap()).ok(), Some(folder()));
    assert_eq!(resolve(&Pc, "shell:Downloads").ok(), Some(folder()));
    let app = "shell:AppsFolder\\Some.App!App";
    assert_eq!(resolve(&Pc, app).ok(), Some(Found::Store(app.into())));
    assert!(
        matches!(resolve(&Pc, "ms-settings:display"), Ok(Found::Store(n)) if n.contains("immersivecontrolpanel"))
    );
    for gone in [
        "no-such-program-7f3a.exe",
        "C:\\no\\such.exe",
        "mailto:a@example.com",
        "sub\\a.exe",
        "shell:AppsFolder\\Not.A.Store.App",
        "shell:AppsFolder\\\\\\server\\share!a",
        "",
    ] {
        assert!(resolve(&Pc, gone).is_err(), "{gone}");
    }
}

#[test]
fn a_network_path_is_refused_untouched() {
    for target in [
        r"\\server\share\a.exe",
        "//server/share/a.exe",
        r"\\?\UNC\server\share\a.exe",
        r"\??\UNC\server\share\a.exe",
        r"\\.\pipe\a",
        r#""\\server\share""#,
    ] {
        let disk = Fake::default();
        assert_eq!(
            resolve(&disk, target).err().map(|e| e.0).as_deref(),
            Some("Files on the network are not looked at"),
            "{target}"
        );
        assert!(disk.seen.lock().unwrap().is_empty(), "{target}");
    }
    assert!(!is_unc(r"\\?\C:\a.exe"));
}

/// A disk made up for the test, which notes every path it is asked about.
#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<String>>,
    /// A junction or link, and where it points.
    links: Vec<(&'static str, &'static str)>,
    folders: Vec<&'static str>,
    /// A shortcut with its icon location and its target.
    shortcuts: Vec<(&'static str, &'static str, &'static str)>,
    /// A reparse point that is no link, and its data.
    reparses: Vec<(&'static str, Vec<u8>)>,
}

impl Fake {
    fn note(&self, path: &std::path::Path) -> String {
        let path = path.to_string_lossy().into_owned();
        self.seen.lock().unwrap().push(path.clone());
        path
    }
}

impl Disk for Fake {
    fn drive(&self, root: &str) -> u32 {
        self.seen.lock().unwrap().push(root.to_owned());
        // `Z:` is a mapped network drive.
        if root.starts_with('Z') { 4 } else { 3 }
    }

    fn look(&self, path: &std::path::Path) -> Option<Look> {
        let path = self.note(path);
        let reparse = self.reparses.iter().any(|(at, _)| *at == path);
        Some(Look {
            attributes: if self.folders.contains(&path.as_str()) {
                0x10
            } else if reparse {
                0x420
            } else {
                0x80
            },
            link: self.links.iter().any(|(at, _)| *at == path),
        })
    }

    fn link(&self, path: &std::path::Path) -> Option<PathBuf> {
        let path = self.note(path);
        let found = self.links.iter().find(|(at, _)| *at == path)?;
        Some(found.1.into())
    }

    fn real(&self, path: &std::path::Path) -> Option<PathBuf> {
        self.note(path);
        Some(path.to_owned())
    }

    fn reparse(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        let path = self.note(path);
        let found = self.reparses.iter().find(|(at, _)| *at == path)?;
        Some(found.1.clone())
    }

    fn shortcut(&self, path: &std::path::Path) -> Option<Shortcut> {
        let path = self.note(path);
        let found = self.shortcuts.iter().find(|(at, ..)| *at == path)?;
        Some(Shortcut {
            icon: found.1.into(),
            index: 0,
            target: found.2.into(),
        })
    }
}

#[test]
fn nothing_on_a_server_is_ever_opened() {
    const SERVER: &str = r"\\server\share\a.exe";
    let disk = || Fake {
        links: vec![
            (r"C:\junction", r"\\server\share"),
            (r"C:\link.exe", r"\??\UNC\server\share\a.exe"),
            (r"C:\mapped", r"Z:\a"),
        ],
        folders: vec![r"C:\dir"],
        shortcuts: vec![
            (r"C:\target.lnk", "", SERVER),
            (r"C:\icon.lnk", SERVER, r"C:\a.exe"),
            (r"C:\a.lnk", "", r"C:\b.lnk"),
            (r"C:\b.lnk", "", r"C:\c.lnk"),
            (r"C:\c.lnk", "", r"C:\d.lnk"),
            (r"C:\d.lnk", "", r"C:\a.exe"),
            (r"C:\empty.lnk", "", ""),
        ],
        ..Default::default()
    };
    for target in [
        r"C:\target.lnk",
        r"C:\icon.lnk",
        r"C:\a.lnk",
        r"C:\empty.lnk",
        r"C:\junction\a.exe",
        r"C:\link.exe",
        r"C:\mapped\a.exe",
        r"Z:\a.exe",
        // A folder with a `desktop.ini`, a `.url` with an `IconFile`, a moved known folder.
        r"C:\dir",
        r"C:\site.url",
        r"C:\s.settingcontent-ms",
        "shell:Personal",
    ] {
        let disk = disk();
        let found = resolve(&disk, target);
        match target {
            r"C:\dir" | "shell:Personal" => assert_eq!(found.ok(), Some(folder()), "{target}"),
            r"C:\site.url" | r"C:\s.settingcontent-ms" => {
                assert!(
                    matches!(found, Ok(Found::Kind { folder: false, .. })),
                    "{target}"
                )
            }
            _ => assert!(found.is_err(), "{target}"),
        }
        let seen = disk.seen.lock().unwrap();
        for path in seen.iter() {
            // Nothing but the drive letter of a mapped drive is ever asked about it.
            assert!(
                path.starts_with(r"C:\") || path == r"Z:\",
                "{target}: {path}"
            );
            assert!(!path.ends_with("desktop.ini"), "{path}");
        }
    }
    // The icon location of a shortcut comes first, and the target is then left alone.
    let disk = disk();
    assert!(resolve(&disk, r"C:\icon.lnk").is_err());
    assert!(!disk.seen.lock().unwrap().iter().any(|p| p == r"C:\a.exe"));
}

/// The servers this PC has an SMB connection to. The port is Windows' own, so it is asked.
fn smb_servers() -> String {
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", "(Get-SmbConnection).ServerName"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Writes a shortcut as Explorer would.
fn shortcut(at: &std::path::Path, target: &str, icon: &str) {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    // SAFETY: COM calls on an object that lives through this block.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(target)).unwrap();
        link.SetIconLocation(&HSTRING::from(icon), 0).unwrap();
        link.cast::<IPersistFile>()
            .unwrap()
            .Save(&HSTRING::from(at), true)
            .unwrap();
    }
}

fn ask_app(target: &std::path::Path) -> Result<Vec<u8>, Error> {
    let ask = serde_json::json!({ "app": target.to_str().unwrap() });
    run(Cursor::new(format!("{ask}\n")))
}

#[test]
fn a_server_on_loopback_sees_no_connection() {
    // A control first: a UNC path that is opened does show up.
    let opened = std::fs::metadata(r"\\localhost\C$\Windows");
    let servers = smb_servers();
    assert!(
        servers.contains("localhost"),
        "no SMB seen: {opened:?}, {servers:?}"
    );

    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let notepad = "C:\\Windows\\System32\\notepad.exe";
    let server = r"\\127.0.0.1\C$\Windows\System32\notepad.exe";
    shortcut(&at("icon.lnk"), notepad, server);
    shortcut(&at("target.lnk"), server, "");
    std::fs::write(
        at("site.url"),
        format!("[InternetShortcut]\r\nURL=http://a.example\r\nIconFile={server}\r\n"),
    )
    .unwrap();
    std::fs::create_dir(at("folder")).unwrap();
    std::fs::write(
        at("folder").join("desktop.ini"),
        format!("[.ShellClassInfo]\r\nIconResource={server},0\r\n"),
    )
    .unwrap();
    let mut marked = std::fs::metadata(at("folder")).unwrap().permissions();
    // What makes the shell read `desktop.ini`.
    marked.set_readonly(true);
    std::fs::set_permissions(at("folder"), marked).unwrap();
    std::os::windows::fs::symlink_dir(r"\\127.0.0.1\C$\Windows", at("linked")).unwrap();
    // Writing these connected. Windows drops an idle connection after a while.
    let until = std::time::Instant::now() + Duration::from_secs(120);
    while smb_servers().contains("127.0.0.1") {
        assert!(
            std::time::Instant::now() < until,
            "the setup's connection stayed"
        );
        thread::sleep(Duration::from_secs(2));
    }

    for refused in ["icon.lnk", "target.lnk"] {
        assert!(ask_app(&at(refused)).is_err(), "{refused}");
    }
    assert!(ask_app(&at("linked").join("notepad.exe")).is_err());
    for plain in ["site.url", "folder"] {
        assert!(ask_app(&at(plain)).is_ok(), "{plain}");
    }
    let after = smb_servers();
    assert!(!after.contains("127.0.0.1"), "{after:?}");
}

#[test]
fn a_real_app_gives_its_icon() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("a.lnk");
    shortcut(&link, "C:\\Windows\\System32\\notepad.exe", "");
    let text = dir.path().join("a.txt");
    std::fs::write(&text, b"x").unwrap();
    for target in [
        "notepad.exe",
        "explorer.exe",
        "msedge.exe",
        "shell:Downloads",
        link.to_str().unwrap(),
        text.to_str().unwrap(),
    ] {
        let out = ask_app(std::path::Path::new(target)).expect(target);
        assert_eq!(size_of_png(&out), (96, 96), "{target}");
        assert!(out.len() <= 64 << 10);
    }
}

#[test]
fn an_icon_on_another_host_is_skipped() {
    let server = Server::new([127, 0, 0, 1], |path| match path {
        "/favicon.ico" => ok(&png(48)),
        _ => ok(b""),
    });
    let other = format!(
        "<link rel=icon href=\"http://localhost:{}/i.png\">",
        server.port
    );
    let site = Server::new([127, 0, 0, 1], move |path| match path {
        "/" => ok(other.as_bytes()),
        "/favicon.ico" => ok(&png(48)),
        _ => not_found(),
    });
    assert_eq!(fetch(&site.url("/")).unwrap().w, 48);
    assert_eq!(server.paths(), Vec::<String>::new());
}

/// The data of an alias as Windows keeps it.
fn alias_data(tag: u32, version: u32, strings: &[&str]) -> Vec<u8> {
    let mut body = version.to_le_bytes().to_vec();
    for text in strings {
        for unit in text.encode_utf16().chain([0]) {
            body.extend_from_slice(&unit.to_le_bytes());
        }
    }
    let mut data = tag.to_le_bytes().to_vec();
    data.extend_from_slice(&(body.len() as u16).to_le_bytes());
    data.extend_from_slice(&[0, 0]);
    data.extend(body);
    data
}

const ALIAS: &str = "Microsoft.Paint_8wekyb3d8bbwe!App";

fn alias_of(id: &str) -> Vec<u8> {
    let target = r"\\server\share\mspaint.exe";
    alias_data(
        APPEXECLINK,
        3,
        &["Microsoft.Paint_8wekyb3d8bbwe", id, target, "0"],
    )
}

#[test]
fn an_alias_gives_its_app_id_and_nothing_else_is_taken() {
    let good = alias_of(ALIAS);
    assert_eq!(alias_id(&good).as_deref(), Some(ALIAS));
    // Cut off anywhere.
    for end in 0..good.len() {
        assert_eq!(alias_id(&good[..end]), None, "{end}");
    }
    // Cut off, with a length that says so: before the id has ended there is none.
    let before_id = 4 + 2 * ("Microsoft.Paint_8wekyb3d8bbwe".len() + 1 + ALIAS.len());
    for length in 0..before_id {
        let mut cut = good[..8 + length].to_vec();
        cut[4..6].copy_from_slice(&(length as u16).to_le_bytes());
        assert_eq!(alias_id(&cut), None, "{length}");
    }
    assert_eq!(alias_id(&alias_data(0xA000_000C, 3, &["p", ALIAS])), None);
    assert_eq!(alias_id(&alias_data(APPEXECLINK, 2, &["p", ALIAS])), None);
    for bad in [
        "NoBang",
        "a!b!c",
        "!App",
        "Package!",
        r"a\..\b!App",
        r"\\server\share!a",
        "a/b!c",
        "a b!c",
        "a:b!c",
        &format!("{}!a", "x".repeat(200)),
    ] {
        assert_eq!(alias_id(&alias_of(bad)), None, "{bad}");
    }
}

#[test]
fn an_alias_is_shown_as_its_store_app_and_its_target_left_alone() {
    let disk = Fake {
        reparses: vec![
            (r"C:\apps\mspaint.exe", alias_of(ALIAS)),
            (r"C:\apps\bad.exe", alias_of("no-bang")),
        ],
        ..Default::default()
    };
    let store = Found::Store(format!("shell:AppsFolder\\{ALIAS}"));
    assert_eq!(resolve(&disk, r"C:\apps\mspaint.exe").ok(), Some(store));
    // Data that is not taken leaves an ordinary program.
    assert!(matches!(
        resolve(&disk, r"C:\apps\bad.exe"),
        Ok(Found::Icon(..))
    ));
    for path in disk.seen.lock().unwrap().iter() {
        assert!(path.starts_with(r"C:\"), "{path}");
    }
}

/// Puts the data on a new file as its reparse point, as installing a Store app does.
fn make_alias(at: &std::path::Path, data: &[u8]) {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::IO::DeviceIoControl;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(0x0020_0000)
        .open(at)
        .unwrap();
    // SAFETY: an open handle and the data with its length. `FSCTL_SET_REPARSE_POINT`.
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            0x0009_00A4,
            Some(data.as_ptr().cast()),
            data.len() as u32,
            None,
            0,
            None,
            None,
        )
    }
    .unwrap();
}

#[test]
fn an_alias_on_the_disk_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("paint.exe");
    make_alias(&file, &alias_of(ALIAS));
    let store = Found::Store(format!("shell:AppsFolder\\{ALIAS}"));
    assert_eq!(resolve(&Pc, file.to_str().unwrap()).ok(), Some(store));

    // The aliases Windows itself made here, if it made any.
    let apps =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(r"Microsoft\WindowsApps");
    let mut proven = 0;
    for entry in std::fs::read_dir(apps).into_iter().flatten().flatten() {
        if let Ok(Found::Store(name)) = resolve(&Pc, entry.path().to_str().unwrap()) {
            let made = ask_app(&entry.path());
            println!(
                "real alias {:?}: {name}, icon {:?}",
                entry.file_name(),
                made.as_ref().map(Vec::len).map_err(|e| &e.0)
            );
            proven += usize::from(made.is_ok());
        }
    }
    println!("real aliases that gave an icon: {proven}; 0 means unproven on a real one");
}
