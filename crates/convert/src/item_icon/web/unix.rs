//! The libcurl side of asking a website, and this system's addresses and routes.

use std::net::IpAddr;

use super::{Address, NO_ICON, REFUSED, Reply, TIMEOUT_MS, UNREACHED, Watch};
use crate::Error;
use crate::curl::{self, Get};

/// Whether an address is this machine's own or on a network it is directly on, whatever its
/// number.
///
/// ponytail: told from the networks of the interfaces; a route added by hand to another network
/// without a router is not seen. The routing table of each system would tell it.
pub(crate) fn on_link(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: a place for the list, which is freed below.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        // No answer counts as near.
        return true;
    }
    let mut near = false;
    let mut next = first;
    // SAFETY: each entry of the list, until its end; a null address or mask is passed over.
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.ifa_next;
        // SAFETY: as above.
        let (address, mask) = unsafe { (bits(entry.ifa_addr), bits(entry.ifa_netmask)) };
        let (Some(address), Some(mask)) = (address, mask) else {
            continue;
        };
        let (wanted, v4) = match ip {
            IpAddr::V4(ip) => (u128::from(u32::from(ip)), true),
            IpAddr::V6(ip) => (u128::from(ip), false),
        };
        // A default route through a tunnel, /0 or two halves, is not a local network.
        if address.1 == v4 && mask.0.count_ones() > 1 && (address.0 ^ wanted) & mask.0 == 0 {
            near = true;
        }
    }
    // SAFETY: the list given above, freed once.
    unsafe { libc::freeifaddrs(first) };
    near
}

/// The number of an address of the list, and whether it is of version 4.
///
/// # Safety
/// `address` is null or an address as `getifaddrs` gives it.
unsafe fn bits(address: *const libc::sockaddr) -> Option<(u128, bool)> {
    // SAFETY: the family says which structure it is.
    unsafe {
        match i32::from(address.as_ref()?.sa_family) {
            libc::AF_INET => {
                let v4 = address.cast::<libc::sockaddr_in>().read_unaligned();
                let number = u32::from_be_bytes(v4.sin_addr.s_addr.to_ne_bytes());
                Some((u128::from(number), true))
            }
            libc::AF_INET6 => {
                let v6 = address.cast::<libc::sockaddr_in6>().read_unaligned();
                Some((u128::from_be_bytes(v6.sin6_addr.s6_addr), false))
            }
            _ => None,
        }
    }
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
