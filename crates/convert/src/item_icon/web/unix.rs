//! The libcurl side of asking a website, and this system's addresses and routes.

use std::net::IpAddr;

use super::{Address, NO_ICON, REFUSED, Reply, TIMEOUT_MS, UNREACHED, Watch};
use crate::Error;
use crate::curl::{self, Get};
use crate::net::{Own, mask_of, near};

/// Whether an address is this machine's own or on a network it is directly on, whatever its
/// number. Where that cannot be told, it is.
///
/// ponytail: told from the networks of the interfaces; a route added by hand to another network
/// without a router is not seen. The routing table of each system would tell it.
pub(crate) fn on_link(ip: IpAddr) -> bool {
    interfaces().is_none_or(|own| near(&own, ip.to_canonical()))
}

/// Every address of every interface with its mask, or nothing when the system does not say.
fn interfaces() -> Option<Vec<Own>> {
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: a place for the list, which is freed below.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return None;
    }
    let mut own = Vec::new();
    let mut next = first;
    // SAFETY: each entry of the list, until its end.
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.ifa_next;
        // SAFETY: an address and a mask of the list. The family is the address's: a mask may
        // have none.
        unsafe {
            let Some(family) = entry.ifa_addr.as_ref().map(|a| i32::from(a.sa_family)) else {
                continue;
            };
            let (size, v4) = match family {
                libc::AF_INET => (size_of::<libc::sockaddr_in>(), true),
                libc::AF_INET6 => (size_of::<libc::sockaddr_in6>(), false),
                _ => continue,
            };
            let address = bytes(entry.ifa_addr, size);
            let Some(number) = mask_of(address, v4) else {
                continue;
            };
            let ip = if v4 {
                IpAddr::from((number as u32).to_be_bytes())
            } else {
                IpAddr::from(number.to_be_bytes())
            };
            own.push((ip, mask_of(bytes(entry.ifa_netmask, size), v4)));
        }
    }
    // SAFETY: the list given above, freed once.
    unsafe { libc::freeifaddrs(first) };
    Some(own)
}

/// The bytes of a socket address of the list, at most `size` of them: macOS cuts a mask short and
/// says how long it is.
///
/// # Safety
/// `address` is null or an address as `getifaddrs` gives it, of a family whose structure has
/// `size` bytes.
unsafe fn bytes<'a>(address: *const libc::sockaddr, size: usize) -> &'a [u8] {
    if address.is_null() {
        return &[];
    }
    #[cfg(target_os = "macos")]
    // SAFETY: an address begins with its length.
    let size = size.min(usize::from(unsafe { (*address).sa_len }));
    // SAFETY: that many bytes are the address's.
    unsafe { std::slice::from_raw_parts(address.cast::<u8>(), size) }
}

/// The parts of an `http` or `https` address without a user name. Strict: a host that two readers
/// could take differently is no host.
pub(crate) fn parts(url: &str) -> Option<Address> {
    let (scheme, rest) = url.split_once("://")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let (host, port) = match authority.strip_prefix('[') {
        Some(inside) => {
            let (ip, after) = inside.split_once(']')?;
            ip.parse::<std::net::Ipv6Addr>().ok()?;
            let port = match after {
                "" => None,
                _ => Some(after.strip_prefix(':')?),
            };
            (format!("[{}]", ip.to_ascii_lowercase()), port)
        }
        None => {
            let (host, port) = match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            };
            let plain = host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
            if host.is_empty() || !plain {
                return None;
            }
            (host.to_ascii_lowercase(), port)
        }
    };
    let port = match port {
        None | Some("") => {
            if secure {
                443
            } else {
                80
            }
        }
        Some(port) if port.bytes().all(|b| b.is_ascii_digit()) => port.parse().ok()?,
        Some(_) => return None,
    };
    let path = path.split('#').next().unwrap_or_default();
    let mut clean = String::new();
    if !path.starts_with('/') {
        clean.push('/');
    }
    for byte in path.bytes() {
        if byte <= b' ' || byte >= 0x7f || b"\"<>\\^`{|}".contains(&byte) {
            clean.push_str(&format!("%{byte:02X}"));
        } else {
            clean.push(char::from(byte));
        }
    }
    Some(Address {
        secure,
        host,
        port,
        path: clean,
    })
}

/// The address itself, written from its parts: what was checked is what is asked for.
pub(crate) fn whole(address: &Address) -> String {
    let scheme = if address.secure { "https" } else { "http" };
    format!(
        "{scheme}://{}:{}{}",
        address.host, address.port, address.path
    )
}

/// A path with its `.` and `..` steps taken. The query, if any, is left as it is.
fn without_dots(path: &str) -> String {
    let (path, query) = path.split_at(path.find('?').unwrap_or(path.len()));
    let mut kept: Vec<&str> = Vec::new();
    let mut steps = path.split('/').skip(1).peekable();
    while let Some(step) = steps.next() {
        match step {
            "." | ".." => {
                if step == ".." {
                    kept.pop();
                }
                // A path that ends in a step ends as a folder.
                if steps.peek().is_none() {
                    kept.push("");
                }
            }
            _ => kept.push(step),
        }
    }
    format!("/{}{query}", kept.join("/"))
}

/// `href` as seen from `base`.
pub(crate) fn join(base: &str, href: &str) -> Option<String> {
    let href = href.trim().split('#').next().unwrap_or_default();
    let scheme = href.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    if scheme {
        return Some(href.to_owned());
    }
    let base = parts(base)?;
    let origin = if base.secure { "https" } else { "http" };
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("{origin}://{rest}"));
    }
    let folder = base.path.split('?').next().unwrap_or_default();
    let path = if href.is_empty() {
        base.path.clone()
    } else if href.starts_with('/') {
        without_dots(href)
    } else if href.starts_with('?') {
        format!("{folder}{href}")
    } else {
        let folder = &folder[..=folder.rfind('/')?];
        without_dots(&format!("{folder}{href}"))
    };
    Some(format!("{origin}://{}:{}{path}", base.host, base.port))
}

/// One `GET`. Gives the reply, or how the request failed. Every address is judged before it is
/// connected to.
pub(super) fn send(address: &Address, watch: &mut Watch, cap: usize) -> Result<Reply, Error> {
    // Without the list of its own networks no address can be judged: nothing is fetched.
    if interfaces().is_none() {
        return Err(Error::new(UNREACHED));
    }
    let url = whole(address);
    let ask = Get {
        url: &url,
        secure: address.secure,
        // Through a proxy the address of the site cannot be seen.
        proxy: false,
        connect_ms: TIMEOUT_MS.into(),
        total_ms: Some(TIMEOUT_MS.into()),
        silent_s: None,
    };
    let (allow, public_only) = (watch.allow, watch.public_only);
    let mut refused = false;
    let mut body = Vec::new();
    let answer = curl::get(
        &ask,
        &mut |ip| {
            let may = !public_only || allow(ip);
            refused |= !may;
            may
        },
        &mut |status, bytes| {
            // A redirect is read to its end, or curl does not say where it leads.
            if status != 200 {
                return (300..400).contains(&status);
            }
            body.extend_from_slice(bytes);
            // One byte more than the cap tells a body that is too large.
            body.len() <= cap
        },
    )?;
    watch.public = answer.peer.map(allow);
    // No answer counts when the address was never seen.
    watch.refused = refused || (public_only && watch.public != Some(true));
    if watch.refused {
        return Err(Error::new(REFUSED));
    }
    if !answer.complete {
        return Err(Error::new(UNREACHED));
    }
    match (answer.status, answer.location) {
        (301 | 302 | 303 | 307 | 308, Some(to)) => Ok(Reply::Redirect(to)),
        (200, _) => Ok(Reply::Body(body)),
        _ => Err(Error::new(NO_ICON)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A neighbour in the network of each of this machine's own interfaces, of both versions
    /// where it has them.
    #[test]
    fn a_neighbour_of_an_interface_is_on_link() {
        let own = interfaces().expect("interfaces");
        let mut tried = 0;
        for (ip, mask) in own {
            let width = if ip.is_ipv4() { 32 } else { 128 };
            // Loopback has its own rule, and a network of one address has no neighbour.
            if ip.is_loopback() || mask.is_some_and(|m| m.count_ones() >= width) {
                continue;
            }
            assert!(mask.is_some(), "{ip}: no mask");
            let neighbour = match ip {
                IpAddr::V4(ip) => IpAddr::from((u32::from(ip) ^ 1).to_be_bytes()),
                IpAddr::V6(ip) => IpAddr::from((u128::from(ip) ^ 1).to_be_bytes()),
            };
            assert!(on_link(neighbour), "{ip} {mask:?}");
            tried += usize::from(ip.is_ipv4());
        }
        assert!(tried > 0, "no interface with a network");
    }

    #[test]
    fn an_address_is_read_strictly() {
        let address = parts("HTTPS://Example.COM/a b?q=1#f").expect("address");
        assert_eq!(whole(&address), "https://example.com:443/a%20b?q=1");
        let address = parts("http://[::1]:8080").expect("address");
        assert_eq!(whole(&address), "http://[::1]:8080/");
        for bad in [
            "ftp://a.example/",
            "https://user:pw@a.example/",
            "https://a.example@b.example/",
            "https://a.example\\@b.example/",
            "https://a%2eexample/",
            "https://a.example:80x/",
            "https://a.example:70000/",
            "https://[::1/",
            "https:///path",
            "a.example",
        ] {
            assert!(parts(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_link_is_joined_to_its_page() {
        let base = "https://a.example/d/e/page?x=1";
        for (href, whole) in [
            ("i.png", "https://a.example:443/d/e/i.png"),
            ("/i.png", "https://a.example:443/i.png"),
            ("../i.png", "https://a.example:443/d/i.png"),
            ("./", "https://a.example:443/d/e/"),
            ("../../../..", "https://a.example:443/"),
            ("?y=2", "https://a.example:443/d/e/page?y=2"),
            ("", "https://a.example:443/d/e/page?x=1"),
            ("//b.example/i", "https://b.example/i"),
            ("http://b.example/i", "http://b.example/i"),
        ] {
            assert_eq!(join(base, href).as_deref(), Some(whole), "{href}");
        }
    }
}
