//! A website's icon, asked of that website alone: with WinHTTP on Windows, with the system's
//! libcurl elsewhere. No cookies, no logins, no referrer and no proxy: the address really
//! connected to has to be checked, and through a proxy it cannot be.

use std::net::IpAddr;

use super::decode;
use crate::Error;
use crate::picture::img::Img;

#[cfg_attr(windows, path = "web/winhttp.rs")]
#[cfg_attr(unix, path = "web/unix.rs")]
mod system;

pub(super) use crate::net::is_public;
pub(super) use system::on_link;
use system::send;
#[cfg(unix)]
pub(crate) use system::whole;
pub(crate) use system::{join, parts};

const PAGE: usize = 512 << 10;
const ICON: usize = 1 << 20;
const REDIRECTS: usize = 5;
/// Links of a page that are kept, and how many of them are tried.
const LINKS: usize = 32;
const TRIES: usize = 3;
const TIMEOUT_MS: i32 = 8000;

const UNREACHED: &str = "The site could not be reached";
const REFUSED: &str = "The site points to an address on a local network";
const NO_ICON: &str = "The site has no icon that can be used";

/// A public address that is not right beside this PC.
pub(super) fn is_outside(ip: IpAddr) -> bool {
    is_public(ip) && !on_link(ip)
}

/// Whether two hosts are one site: the same, `www` or not, or one with labels in front of the
/// other.
fn related(a: &str, b: &str) -> bool {
    let bare = |host: &str| {
        host.strip_prefix("www.")
            .unwrap_or(host)
            .trim_end_matches('.')
            .to_owned()
    };
    let (a, b) = (bare(a), bare(b));
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long
        || (short.contains('.')
            && short.parse::<IpAddr>().is_err()
            && long.ends_with(&format!(".{short}")))
}

/// Whether the icon at `url` may be asked for, given the address the page really came from.
fn may_fetch(page: &str, url: &str) -> bool {
    let (Some(page), Some(url)) = (parts(page), parts(url)) else {
        return false;
    };
    // No step down from a secure page.
    related(&page.host, &url.host) && (url.secure || !page.secure)
}

#[derive(Debug)]
pub(crate) struct Address {
    pub(crate) secure: bool,
    pub(crate) host: String,
    pub(crate) port: u16,
    /// Path and query.
    pub(crate) path: String,
}

/// What the callback of one request knows.
struct Watch {
    /// Given the address connected to; false stops the request before it is sent.
    allow: fn(IpAddr) -> bool,
    public_only: bool,
    public: Option<bool>,
    refused: bool,
}

enum Reply {
    Body(Vec<u8>),
    Redirect(String),
}

/// Who may be asked, decided by the address the user typed.
struct Site {
    allow: fn(IpAddr) -> bool,
    typed: String,
    /// Unknown until the typed host has been connected to.
    local: Option<bool>,
    /// Once the page is there: the host it came from. Its icon comes from that site only.
    only: Option<String>,
}

impl Site {
    /// Follows redirects. Gives the address that answered and at most `cap + 1` bytes.
    fn get(&mut self, url: &str, cap: usize) -> Result<(String, Vec<u8>), Error> {
        let mut url = url.to_owned();
        for _ in 0..=REDIRECTS {
            let address = parts(&url).ok_or_else(|| Error::new(NO_ICON))?;
            // A local site may use only its own host.
            if self.local == Some(true) && address.host != self.typed {
                return Err(Error::new(REFUSED));
            }
            if self
                .only
                .as_deref()
                .is_some_and(|only| !related(only, &address.host))
            {
                return Err(Error::new(NO_ICON));
            }
            let mut watch = Watch {
                allow: self.allow,
                public_only: self.local == Some(false),
                public: None,
                refused: false,
            };
            let reply = send(&address, &mut watch, cap);
            if self.local.is_none() {
                self.local = watch.public.map(|public| !public);
            }
            match reply? {
                Reply::Body(body) => return Ok((url, body)),
                Reply::Redirect(to) => {
                    let next = join(&url, &to).ok_or_else(|| Error::new(NO_ICON))?;
                    if address.secure && !parts(&next).is_some_and(|next| next.secure) {
                        return Err(Error::new("The site sends from https to http"));
                    }
                    url = next;
                }
            }
        }
        Err(Error::new("The site redirects too often"))
    }
}

/// What a `<link>` offers as an icon.
#[derive(Debug, PartialEq)]
struct Link {
    href: String,
    /// Lower is better.
    rank: (u8, u32),
}

/// The attributes of the tag that starts at `at`, and where it ends. One pass, never back.
fn attributes(html: &[u8], mut at: usize) -> (Vec<(String, String)>, usize) {
    let mut found = Vec::new();
    let text = |from: usize, to: usize| String::from_utf8_lossy(&html[from..to]).into_owned();
    let skip = |at: &mut usize, what: fn(u8) -> bool| {
        while *at < html.len() && what(html[*at]) {
            *at += 1;
        }
    };
    loop {
        skip(&mut at, |b| b.is_ascii_whitespace() || b == b'/');
        if at >= html.len() || html[at] == b'>' {
            return (found, at + 1);
        }
        let from = at;
        at += 1;
        skip(&mut at, |b| {
            !(b.is_ascii_whitespace() || b"=/>".contains(&b))
        });
        let name = text(from, at).to_ascii_lowercase();
        skip(&mut at, |b| b.is_ascii_whitespace());
        let mut value = String::new();
        if html.get(at) == Some(&b'=') {
            at += 1;
            skip(&mut at, |b| b.is_ascii_whitespace());
            match html.get(at) {
                Some(&quote @ (b'"' | b'\'')) => {
                    let from = at + 1;
                    at = from;
                    while at < html.len() && html[at] != quote {
                        at += 1;
                    }
                    value = text(from, at.min(html.len()));
                    at += 1;
                }
                _ => {
                    let from = at;
                    skip(&mut at, |b| !(b.is_ascii_whitespace() || b == b'>'));
                    value = text(from, at);
                }
            }
        }
        if found.len() < 16 {
            found.push((name, value.replace("&amp;", "&")));
        }
    }
}

/// Where `needle` next is, without regard to case.
fn find(html: &[u8], from: usize, needle: &[u8]) -> usize {
    html.get(from..)
        .and_then(|rest| {
            rest.windows(needle.len())
                .position(|w| w.eq_ignore_ascii_case(needle))
        })
        .map_or(html.len(), |at| from + at)
}

fn rank(rel: &str, sizes: &str, kind: &str, href: &str) -> (u8, u32) {
    let svg = kind.contains("svg")
        || sizes == "any"
        || href
            .split(['?', '#'])
            .next()
            .is_some_and(|p| p.ends_with(".svg"));
    if svg {
        return (0, 1);
    }
    let sizes: Vec<u32> = sizes
        .split_ascii_whitespace()
        .filter_map(|s| s.split(['x', 'X']).next()?.parse().ok())
        .collect();
    if let Some(good) = sizes.iter().filter(|s| (64..=256).contains(*s)).max() {
        // 96 is what is drawn.
        return (0, good.abs_diff(96) + 2);
    }
    match sizes.iter().max() {
        // An Apple touch icon is 180 pixels when it does not say.
        None if rel.contains("apple-touch-icon") => (0, 100),
        Some(&size) if size > 256 => (1, size),
        None => (2, 0),
        Some(&size) => (3, 64 - size.min(63)),
    }
}

/// The base address and the icon links of a page, best first.
fn links(html: &[u8]) -> (Option<String>, Vec<Link>) {
    let mut base = None;
    let mut found: Vec<Link> = Vec::new();
    let mut at = 0;
    while at < html.len() {
        if html[at] != b'<' {
            at += 1;
            continue;
        }
        if html[at..].starts_with(b"<!--") {
            at = find(html, at + 4, b"-->") + 3;
            continue;
        }
        let from = at + 1;
        let mut end = from;
        while end < html.len() && html[end].is_ascii_alphanumeric() {
            end += 1;
        }
        let tag = html[from..end].to_ascii_lowercase();
        if tag.is_empty() {
            at += 1;
            continue;
        }
        let (attributes, after) = attributes(html, end);
        at = after;
        let get = |name: &str| {
            attributes
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.trim())
        };
        match tag.as_slice() {
            b"script" => at = find(html, at, b"</script"),
            b"style" => at = find(html, at, b"</style"),
            b"base" => base = base.or_else(|| get("href").map(str::to_owned)),
            b"link" if found.len() < LINKS => {
                let rel = get("rel").unwrap_or_default().to_ascii_lowercase();
                let icon = rel.split_ascii_whitespace().any(|r| {
                    matches!(
                        r,
                        "icon" | "apple-touch-icon" | "apple-touch-icon-precomposed"
                    )
                });
                if let Some(href) = get("href").filter(|h| icon && !h.is_empty()) {
                    let sizes = get("sizes").unwrap_or_default().to_ascii_lowercase();
                    let kind = get("type").unwrap_or_default().to_ascii_lowercase();
                    let rank = rank(&rel, &sizes, &kind, &href.to_ascii_lowercase());
                    // Kept in order, the first of equals first.
                    let at = found.partition_point(|link| link.rank <= rank);
                    let href = href.to_owned();
                    found.insert(at, Link { href, rank });
                }
            }
            _ => {}
        }
    }
    (base, found)
}

/// The addresses to try for what the user typed: no query and no fragment, `https` first.
pub(super) fn typed(address: &str) -> Vec<String> {
    let address = address.trim();
    let address = address.split(['?', '#']).next().unwrap_or_default();
    if address.contains("://") {
        vec![address.to_owned()]
    } else {
        vec![format!("https://{address}"), format!("http://{address}")]
    }
}

/// The best icon of the site at `address`. `allow` says which addresses are public.
pub(super) fn icon(address: &str, allow: fn(IpAddr) -> bool) -> Result<Img, Error> {
    let mut error = Error::new("This is not a web address");
    for url in typed(address) {
        let Some(first) = parts(&url) else {
            continue;
        };
        let mut site = Site {
            allow,
            typed: first.host,
            local: None,
            only: None,
        };
        let (page, html) = match site.get(&url, PAGE) {
            Ok(got) => got,
            Err(e) => {
                let reached = site.local.is_some();
                error = e;
                if !reached {
                    continue;
                }
                // The site answered, only not with a page.
                (url.clone(), Vec::new())
            }
        };
        let (base, found) = links(&html[..html.len().min(PAGE)]);
        let base = base
            .and_then(|b| join(&page, &b))
            .unwrap_or_else(|| page.clone());
        site.only = parts(&page).map(|page| page.host);
        let tries = found
            .iter()
            .filter_map(|link| join(&base, &link.href))
            .filter(|url| may_fetch(&page, url))
            .take(TRIES)
            .chain(join(&page, "/favicon.ico"));
        for url in tries {
            let url = url.split('#').next().unwrap_or_default();
            match site.get(url, ICON) {
                Ok((_, body)) if body.len() > ICON => error = Error::new("The icon is too large"),
                Ok((_, body)) => match decode(&body) {
                    Ok(img) => return Ok(img),
                    Err(_) => error = Error::new(NO_ICON),
                },
                Err(e) => error = e,
            }
        }
        return Err(error);
    }
    Err(error)
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    #[test]
    fn link_rel_variants_are_ranked() {
        let (base, found) = links(
            br##"<html><head><!-- <link rel=icon href=no.png> --><script>"<link rel=icon href=no2.png>"</script>
            <BASE HREF='/assets/'><link rel="Shortcut Icon" href=a.ico><link rel="icon" sizes="16x16" href="small.png">
            <link rel="apple-touch-icon" href="touch.png?v=1&amp;x=2"><link rel="icon" sizes="96x96" href="best.png">
            <link rel="stylesheet" href="x.css"><link rel="mask-icon" href="mask.svg">"##,
        );
        assert_eq!(base.as_deref(), Some("/assets/"));
        let hrefs: Vec<&str> = found.iter().map(|l| l.href.as_str()).collect();
        assert_eq!(
            hrefs,
            ["best.png", "touch.png?v=1&x=2", "a.ico", "small.png"]
        );
    }

    #[test]
    fn an_html_bomb_is_read_once() {
        for bomb in [
            "<link rel=icon href=a ".repeat(PAGE / 22),
            "<a ".repeat(PAGE / 3),
            "<link href=\"".to_owned() + &"<".repeat(PAGE),
            "<".repeat(PAGE),
            "<!--".repeat(PAGE / 4),
        ] {
            let started = std::time::Instant::now();
            assert!(links(bomb.as_bytes()).1.len() <= LINKS);
            assert!(started.elapsed().as_secs() < 5);
        }
    }

    #[test]
    fn only_the_site_and_its_subdomains_are_related() {
        for (a, b) in [
            ("a.example", "a.example"),
            ("a.example", "cdn.a.example"),
            ("static.a.example", "a.example"),
            ("www.a.example", "cdn.a.example"),
            ("a.example", "www.a.example"),
        ] {
            assert!(related(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("a.example", "b.example"),
            ("a.example", "xa.example"),
            ("a.example", "a.example.evil.test"),
            ("cdn.a.example", "img.a.example"),
            ("example", "a.example"),
            ("127.0.0.1", "localhost"),
        ] {
            assert!(!related(a, b), "{a} {b}");
        }
    }

    #[test]
    fn no_step_down_from_the_page_really_loaded() {
        let secure = "https://a.example/";
        assert!(!may_fetch(secure, "http://a.example/i.png"));
        assert!(may_fetch(secure, "https://a.example/i.png"));
        assert!(may_fetch("http://a.example/", "http://a.example/i.png"));
    }

    #[test]
    fn the_pcs_own_and_on_link_addresses_are_not_public() {
        assert!(on_link("127.0.0.1".parse().unwrap()));
        // The address this PC would use. Connecting a UDP socket sends nothing.
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        socket.connect("198.51.100.1:53").unwrap();
        let own = socket.local_addr().unwrap().ip();
        assert!(on_link(own), "{own}");
        assert!(!is_outside(own));
        // Reached through the router.
        assert!(!on_link("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn a_typed_address_loses_its_query_and_gets_https_first() {
        assert_eq!(
            typed(" example.com/a?token=1#x "),
            ["https://example.com/a", "http://example.com/a"]
        );
        assert_eq!(typed("http://example.com#f"), ["http://example.com"]);
        assert!(parts("https://user:pw@example.com/").is_none());
        assert!(parts("ftp://example.com/").is_none());
    }
}
