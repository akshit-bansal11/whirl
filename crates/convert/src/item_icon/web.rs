//! A website's icon, asked of that website alone, with WinHTTP. No cookies, no logins, no Windows
//! logon, no referrer and no proxy: the address Windows really connects to has to be checked, and
//! through a proxy it cannot be.

use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use windows::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_INET};
use windows::Win32::UI::Shell::UrlCombineW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::decode;
use crate::Error;
use crate::picture::img::Img;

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

/// Whether an address is one of the public internet.
pub(super) fn is_public(ip: IpAddr) -> bool {
    fn v4(ip: Ipv4Addr) -> bool {
        let [a, b, c, _] = ip.octets();
        !(a == 0
            || a == 10
            || a == 127
            || a >= 224
            || (a == 100 && (64..128).contains(&b))
            || (a == 169 && b == 254)
            || (a == 172 && (16..32).contains(&b))
            || (a == 192 && b == 0 && c == 0)
            || (a == 192 && b == 168)
            || (a == 198 && (b == 18 || b == 19)))
    }
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            let s = ip.segments();
            let inside = |high: u16, low: u16| {
                let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
                v4(Ipv4Addr::new(a, b, c, d))
            };
            if let Some(mapped) = ip.to_ipv4_mapped() {
                v4(mapped)
            } else if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0; 4] {
                inside(s[6], s[7])
            } else if s[0] == 0x2002 {
                inside(s[1], s[2])
            } else {
                // Only global unicast, 2000::/3.
                (s[0] & 0xe000) == 0x2000
            }
        }
    }
}

/// Whether an address is this PC's own or on a network it is directly on, whatever its number:
/// no router is between.
pub(super) fn on_link(ip: IpAddr) -> bool {
    let to = SOCKADDR_INET::from(SocketAddr::new(ip.to_canonical(), 0));
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: the address asked about and two structures to be filled.
    let found = unsafe { GetBestRoute2(None, 0, None, &to, 0, &mut route, &mut source) };
    // No answer counts as near.
    if found.0 != 0 {
        return true;
    }
    // SAFETY: the family says which member of the union is filled.
    let direct = unsafe {
        if route.NextHop.si_family == AF_INET {
            route.NextHop.Ipv4.sin_addr.S_un.S_addr == 0
        } else {
            route.NextHop.Ipv6.sin6_addr.u.Byte == [0; 16]
        }
    };
    // A tunnel's default route, /0 or two halves, has no next hop either and is not a local net.
    direct && route.DestinationPrefix.PrefixLength > 1
}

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

/// The parts of an `http` or `https` address without a user name.
pub(crate) fn parts(url: &str) -> Option<Address> {
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut c = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwSchemeLength: u32::MAX,
        dwHostNameLength: u32::MAX,
        dwUserNameLength: u32::MAX,
        dwPasswordLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        ..Default::default()
    };
    // SAFETY: the parts point into `wide`, which outlives their use here.
    unsafe {
        WinHttpCrackUrl(&wide, 0, &mut c).ok()?;
        let text = |from: PWSTR, length: u32| {
            if from.is_null() || length == 0 {
                String::new()
            } else {
                String::from_utf16_lossy(std::slice::from_raw_parts(from.0, length as usize))
            }
        };
        let scheme = text(c.lpszScheme, c.dwSchemeLength).to_ascii_lowercase();
        let secure = match scheme.as_str() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let host = text(c.lpszHostName, c.dwHostNameLength).to_ascii_lowercase();
        if host.is_empty() || c.dwUserNameLength != 0 || c.dwPasswordLength != 0 {
            return None;
        }
        let mut path = text(c.lpszUrlPath, c.dwUrlPathLength);
        path.push_str(&text(c.lpszExtraInfo, c.dwExtraInfoLength));
        let path = path.split('#').next().unwrap_or_default();
        Some(Address {
            secure,
            host,
            port: c.nPort,
            path: if path.is_empty() {
                "/".into()
            } else {
                path.into()
            },
        })
    }
}

/// `href` as seen from `base`.
pub(crate) fn join(base: &str, href: &str) -> Option<String> {
    let mut out = [0u16; 2100];
    let mut length = out.len() as u32;
    // SAFETY: two null-terminated strings and a buffer of the length given.
    unsafe {
        UrlCombineW(
            &HSTRING::from(base),
            &HSTRING::from(href),
            Some(PWSTR(out.as_mut_ptr())),
            &mut length,
            0,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(out.get(..length as usize)?))
}

/// What the callback of one request knows.
struct Watch {
    /// Given the address connected to; false stops the request before it is sent.
    allow: fn(IpAddr) -> bool,
    public_only: bool,
    public: Option<bool>,
    refused: bool,
}

impl Watch {
    /// Stops the request of the callback that calls this.
    unsafe fn refuse(&mut self, request: *mut c_void) {
        if !self.refused {
            self.refused = true;
            // SAFETY: WinHTTP allows closing a handle from its callback; the owner then leaves
            // it alone.
            let _ = unsafe { WinHttpCloseHandle(request) };
        }
    }
}

unsafe extern "system" fn connected(
    request: *mut c_void,
    context: usize,
    status: u32,
    information: *mut c_void,
    _length: u32,
) {
    if context == 0 {
        return;
    }
    if status == WINHTTP_CALLBACK_STATUS_SENDING_REQUEST {
        // SAFETY: the context is the `Watch` of the request being sent on this thread.
        let watch = unsafe { &mut *(context as *mut Watch) };
        // WinHTTP may send over a connection it kept, which was never checked here.
        if watch.public_only && watch.public != Some(true) {
            // SAFETY: as below.
            unsafe { watch.refuse(request) };
        }
        return;
    }
    if status != WINHTTP_CALLBACK_STATUS_CONNECTED_TO_SERVER {
        return;
    }
    // SAFETY: the context is the `Watch` of the request being sent on this thread, and the
    // information is the null-terminated address.
    let (watch, ip) = unsafe {
        let mut length = 0;
        let text = information.cast::<u16>();
        while !text.is_null() && length < 64 && *text.add(length) != 0 {
            length += 1;
        }
        let ip = (!text.is_null())
            .then(|| String::from_utf16_lossy(std::slice::from_raw_parts(text, length)));
        (&mut *(context as *mut Watch), ip)
    };
    let ip: Option<IpAddr> = ip.and_then(|ip| {
        ip.trim_matches(['[', ']'])
            .split('%')
            .next()
            .and_then(|ip| ip.parse().ok())
    });
    // An address that cannot be read counts as a local one.
    let public = ip.is_some_and(watch.allow);
    watch.public = Some(public);
    if watch.public_only && !public {
        // SAFETY: the request the callback is for.
        unsafe { watch.refuse(request) };
    }
}

/// A WinHTTP handle that closes itself.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Error> {
        if handle.is_null() {
            Err(Error::new(UNREACHED))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: ours, and closed only here.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// The request handle. The callback closes it when it refuses, and then nothing else does.
struct Request {
    handle: Handle,
    watch: *const Watch,
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the watch outlives the request, and the callback runs on this thread only.
        if unsafe { (*self.watch).refused } {
            self.handle.0 = std::ptr::null_mut();
        }
    }
}

enum Reply {
    Body(Vec<u8>),
    Redirect(String),
}

/// One `GET`. Gives the reply, or how the request failed.
fn send(address: &Address, watch: &mut Watch, cap: usize) -> Result<Reply, Error> {
    let failed = |_| Error::new(UNREACHED);
    // SAFETY: WinHTTP calls on handles owned by this function, in the order they are made, with
    // buffers of the sizes given. `watch` outlives the request.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Whirl"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
            .map_err(failed)?;
        let server = Handle::new(WinHttpConnect(
            session.0,
            &HSTRING::from(address.host.as_str()),
            address.port,
            0,
        ))?;
        let handle = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(address.path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if address.secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ))?;
        let watch = std::ptr::from_mut(watch);
        let request = Request { handle, watch };
        for (option, value) in [
            (
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_COOKIES
                    | WINHTTP_DISABLE_AUTHENTICATION
                    | WINHTTP_DISABLE_REDIRECTS
                    | WINHTTP_DISABLE_KEEP_ALIVE,
            ),
            (
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
            ),
        ] {
            WinHttpSetOption(Some(request.handle.0), option, Some(&value.to_ne_bytes()))
                .map_err(failed)?;
        }
        WinHttpSetStatusCallback(
            request.handle.0,
            Some(connected),
            WINHTTP_CALLBACK_STATUS_CONNECTING_TO_SERVER
                | WINHTTP_CALLBACK_STATUS_CONNECTED_TO_SERVER
                | WINHTTP_CALLBACK_STATUS_SENDING_REQUEST
                | WINHTTP_CALLBACK_STATUS_REQUEST_SENT,
            0,
        );
        let sent = WinHttpSendRequest(request.handle.0, None, None, 0, 0, watch as usize);
        // The callback may have closed it. No answer counts when the address was never seen.
        if (*watch).refused || ((*watch).public_only && (*watch).public != Some(true)) {
            return Err(Error::new(REFUSED));
        }
        let received =
            sent.and_then(|()| WinHttpReceiveResponse(request.handle.0, std::ptr::null_mut()));
        if (*watch).refused {
            return Err(Error::new(REFUSED));
        }
        received.map_err(failed)?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.handle.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(failed)?;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let mut to = [0u16; 2100];
            let mut size = size_of_val(&to) as u32;
            WinHttpQueryHeaders(
                request.handle.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(to.as_mut_ptr().cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(failed)?;
            let to = to.get(..size as usize / 2).unwrap_or_default();
            return Ok(Reply::Redirect(String::from_utf16_lossy(to)));
        }
        if status != 200 {
            return Err(Error::new(NO_ICON));
        }
        // One byte more than the cap tells a body that is too large.
        let mut body = Vec::new();
        let mut buffer = [0u8; 16 << 10];
        while body.len() <= cap {
            let mut got = 0;
            WinHttpReadData(
                request.handle.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut got,
            )
            .map_err(failed)?;
            if got == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..got as usize]);
        }
        Ok(Reply::Body(body))
    }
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
    fn only_public_addresses_are_public() {
        for public in [
            "1.1.1.1",
            "93.184.216.34",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
        for local in [
            "0.0.0.0",
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "2002:c0a8:101::1",
        ] {
            assert!(!is_public(local.parse().unwrap()), "{local}");
        }
    }

    #[test]
    fn a_handle_the_callback_closed_is_left_alone() {
        // SAFETY: a session handle of this test, closed once.
        unsafe {
            let session = WinHttpOpen(
                w!("Whirl"),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            assert!(!session.is_null());
            let watch = Watch {
                allow: is_public,
                public_only: true,
                public: None,
                refused: true,
            };
            drop(Request {
                handle: Handle(session),
                watch: &watch,
            });
            // Still open: its owner did not close it a second time.
            assert!(WinHttpCloseHandle(session).is_ok());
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
