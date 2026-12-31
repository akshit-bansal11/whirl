//! The WinHTTP side of asking a website, and Windows' own reading of addresses and routes.

use std::ffi::c_void;
use std::net::{IpAddr, SocketAddr};

use windows::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_INET};
use windows::Win32::UI::Shell::UrlCombineW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::{Address, NO_ICON, REFUSED, Reply, TIMEOUT_MS, UNREACHED, Watch};
use crate::Error;

/// Whether an address is this PC's own or on a network it is directly on, whatever its number:
/// no router is between.
pub(crate) fn on_link(ip: IpAddr) -> bool {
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

/// One `GET`. Gives the reply, or how the request failed.
pub(super) fn send(address: &Address, watch: &mut Watch, cap: usize) -> Result<Reply, Error> {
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

#[cfg(test)]
mod tests {
    use super::super::is_public;
    use super::*;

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

}
