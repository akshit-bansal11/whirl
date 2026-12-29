//! Each form of app target, and a website served by the test itself. Nothing here leaves the PC.

use std::io::{Cursor, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::shell::{Found, is_unc, resolve};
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
        let got = fetch(&server.url("/"));
        println!("DIAG icon={icon} ok={} server={:?} inside={:?}", got.is_ok(), server.paths(), inside.paths());
        assert!(got.is_err());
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
    let (img, _) = wic::decode(&out, false, MAX_PIXELS).unwrap();
    assert_eq!((img.get(48, 10)[3], img.get(48, 48)[3]), (0, 255));
    let refused = run(Cursor::new(b"{\"picture\":null}\n<svg/>".to_vec()));
    assert_eq!(
        refused.unwrap_err().0,
        "Pick a PNG, JPG, ICO or WEBP picture"
    );
}

fn file_of(target: &str) -> PathBuf {
    match resolve(target) {
        Ok(Found::File(path)) => path,
        other => panic!("{target}: {:?}", other.map_err(|e| e.0)),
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
    assert!(file_of(system.to_str().unwrap()).is_dir());
    for named in ["shell:Downloads", "shell:AppsFolder\\Some.App!App"] {
        assert_eq!(resolve(named).ok(), Some(Found::Named(named.into())));
    }
    assert!(
        matches!(resolve("ms-settings:display"), Ok(Found::Named(n)) if n.contains("immersivecontrolpanel"))
    );
    for gone in [
        "no-such-program-7f3a.exe",
        "C:\\no\\such.exe",
        "mailto:a@example.com",
        "sub\\a.exe",
        "",
    ] {
        assert!(resolve(gone).is_err(), "{gone}");
    }
}

#[test]
fn a_network_path_is_refused_untouched() {
    for target in [
        r"\\server\share\a.exe",
        "//server/share/a.exe",
        r"\\?\UNC\server\share\a.exe",
        r#""\\server\share""#,
        r"shell:AppsFolder\\\server\share",
    ] {
        let started = std::time::Instant::now();
        assert_eq!(
            resolve(target).err().map(|e| e.0).as_deref(),
            Some("Files on the network are not looked at"),
            "{target}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }
    assert!(!is_unc(r"\\?\C:\a.exe"));
}

#[test]
fn a_real_app_gives_its_icon() {
    for target in ["notepad.exe", "explorer.exe", "msedge.exe"] {
        let out = run(Cursor::new(format!("{{\"app\":\"{target}\"}}\n"))).unwrap();
        assert_eq!(size_of_png(&out), (96, 96), "{target}");
        assert!(out.len() <= 64 << 10);
    }
}
