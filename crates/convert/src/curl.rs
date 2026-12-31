//! The system's own libcurl, loaded when it is first needed: nothing of it is part of Whirl.
//! One `GET`: no redirect is followed, no cookie, login or `.netrc` is used, and certificates and
//! host names are checked.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use crate::Error;

#[cfg(target_os = "macos")]
const NAMES: &[&CStr] = &[c"/usr/lib/libcurl.4.dylib"];
#[cfg(not(target_os = "macos"))]
const NAMES: &[&CStr] = &[c"libcurl.so.4", c"libcurl-gnutls.so.4"];

/// What is said where there is no libcurl that can be used.
pub(crate) const MISSING: &str =
    "This needs the system's libcurl with secure connections, which was not found";

/// 7.61.0, the one of the oldest systems the program is for.
const OLDEST: c_uint = 0x07_3d00;
/// 7.85.0 names protocols by text.
const NAMED_PROTOCOLS: c_uint = 0x07_5500;
const WITH_TLS: c_int = 1 << 2;

const URL: c_int = 10002;
const PROXY: c_int = 10004;
const WRITE_TO: c_int = 10001;
const WRITE: c_int = 20011;
const USER_AGENT: c_int = 10018;
const LOW_SPEED_LIMIT: c_int = 19;
const LOW_SPEED_TIME: c_int = 20;
const NETRC: c_int = 51;
const FOLLOW: c_int = 52;
const VERIFY_PEER: c_int = 64;
const VERIFY_HOST: c_int = 81;
const HTTP_VERSION: c_int = 84;
const NO_SIGNAL: c_int = 99;
const TIMEOUT_MS: c_int = 155;
const CONNECT_TIMEOUT_MS: c_int = 156;
const PROTOCOLS: c_int = 181;
const REDIRECT_PROTOCOLS: c_int = 182;
const OPEN_SOCKET_DATA: c_int = 10164;
const NO_PROXY: c_int = 10177;
const PROTOCOLS_TEXT: c_int = 10318;
const REDIRECT_PROTOCOLS_TEXT: c_int = 10319;
const OPEN_SOCKET: c_int = 20163;

const RESPONSE_CODE: c_int = 0x20_0000 + 2;
const REDIRECT_URL: c_int = 0x10_0000 + 31;
const PRIMARY_IP: c_int = 0x10_0000 + 32;

/// The start of `curl_version_info_data`, as every version has it.
#[repr(C)]
struct VersionInfo {
    age: c_int,
    version: *const c_char,
    number: c_uint,
    host: *const c_char,
    features: c_int,
}

/// `struct curl_sockaddr`: the address may be longer than the type says.
#[repr(C)]
struct SocketAddress {
    family: c_int,
    kind: c_int,
    protocol: c_int,
    length: c_uint,
    address: libc::sockaddr,
}

type Easy = *mut c_void;

struct Api {
    init: unsafe extern "C" fn() -> Easy,
    cleanup: unsafe extern "C" fn(Easy),
    perform: unsafe extern "C" fn(Easy) -> c_int,
    /// Variadic in C, and declared so: arm64 macOS passes such arguments another way.
    set: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    info: unsafe extern "C" fn(Easy, c_int, ...) -> c_int,
    number: c_uint,
}

fn load() -> Option<Api> {
    // SAFETY: a system library by a fixed name; its functions have the types of curl's headers,
    // and it stays loaded for the life of the program.
    unsafe {
        let library = NAMES.iter().find_map(|name| {
            let library = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            (!library.is_null()).then_some(library)
        })?;
        macro_rules! find {
            ($name:literal, $kind:ty) => {{
                let symbol = libc::dlsym(library, $name.as_ptr());
                if symbol.is_null() {
                    return None;
                }
                std::mem::transmute::<*mut c_void, $kind>(symbol)
            }};
        }
        type Version = unsafe extern "C" fn(c_int) -> *const VersionInfo;
        type Variadic = unsafe extern "C" fn(Easy, c_int, ...) -> c_int;
        let global = find!(c"curl_global_init", unsafe extern "C" fn(c_long) -> c_int);
        let version = find!(c"curl_version_info", Version);
        // CURL_GLOBAL_DEFAULT.
        if global(3) != 0 {
            return None;
        }
        let about = version(0).as_ref()?;
        if about.number < OLDEST || about.features & WITH_TLS == 0 {
            return None;
        }
        Some(Api {
            init: find!(c"curl_easy_init", unsafe extern "C" fn() -> Easy),
            cleanup: find!(c"curl_easy_cleanup", unsafe extern "C" fn(Easy)),
            perform: find!(c"curl_easy_perform", unsafe extern "C" fn(Easy) -> c_int),
            set: find!(c"curl_easy_setopt", Variadic),
            info: find!(c"curl_easy_getinfo", Variadic),
            number: about.number,
        })
    }
}

fn api() -> Result<&'static Api, Error> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(load)
        .as_ref()
        .ok_or_else(|| Error::new(MISSING))
}

/// One request.
pub(crate) struct Get<'a> {
    pub(crate) url: &'a str,
    /// The only protocol: `https`, or `http` where that was asked for.
    pub(crate) secure: bool,
    /// The proxy the environment names, or none at all.
    pub(crate) proxy: bool,
    pub(crate) connect_ms: c_long,
    /// The most the whole request may take.
    pub(crate) total_ms: Option<c_long>,
    /// Gives up after this many seconds without a byte.
    pub(crate) silent_s: Option<c_long>,
}

/// What came of a request.
pub(crate) struct Answer {
    /// Nothing went wrong, or `body` stopped it.
    pub(crate) complete: bool,
    pub(crate) status: u32,
    /// Where a redirect leads, as a whole address.
    pub(crate) location: Option<String>,
    /// The address that was connected to.
    pub(crate) peer: Option<IpAddr>,
}

struct Call<'a> {
    api: &'static Api,
    easy: Easy,
    allow: &'a mut dyn FnMut(IpAddr) -> bool,
    body: &'a mut dyn FnMut(u32, &[u8]) -> bool,
    stopped: bool,
}

/// The address curl is about to connect to.
///
/// # Safety
/// `socket` is what curl gives its open-socket function.
unsafe fn address(socket: *const SocketAddress) -> Option<IpAddr> {
    // SAFETY: the family says which structure the address is, and curl gives it whole.
    unsafe {
        let start = &raw const (*socket).address;
        match (*socket).family {
            libc::AF_INET => {
                let v4 = start.cast::<libc::sockaddr_in>().read_unaligned();
                Some(Ipv4Addr::from(v4.sin_addr.s_addr.to_ne_bytes()).into())
            }
            libc::AF_INET6 => {
                let v6 = start.cast::<libc::sockaddr_in6>().read_unaligned();
                Some(Ipv6Addr::from(v6.sin6_addr.s6_addr).into())
            }
            _ => None,
        }
    }
}

/// Every connection goes through here, so an address that is refused never gets a socket.
unsafe extern "C" fn open_socket(
    call: *mut c_void,
    _purpose: c_int,
    socket: *mut SocketAddress,
) -> c_int {
    // SAFETY: `call` is the `Call` of the request being performed on this thread, and `socket`
    // is curl's.
    unsafe {
        let call = &mut *call.cast::<Call>();
        if !address(socket).is_some_and(|ip| (call.allow)(ip)) {
            return -1;
        }
        let made = libc::socket((*socket).family, (*socket).kind, (*socket).protocol);
        if made >= 0 {
            libc::fcntl(made, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        made
    }
}

unsafe extern "C" fn write(
    bytes: *const u8,
    size: usize,
    count: usize,
    call: *mut c_void,
) -> usize {
    // SAFETY: `call` as above, and curl gives `size * count` bytes.
    unsafe {
        let call = &mut *call.cast::<Call>();
        let length = size * count;
        let mut status: c_long = 0;
        (call.api.info)(call.easy, RESPONSE_CODE, &raw mut status);
        if (call.body)(status as u32, std::slice::from_raw_parts(bytes, length)) {
            length
        } else {
            call.stopped = true;
            // Anything but the length ends the request.
            0
        }
    }
}

struct Handle(&'static Api, Easy);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: ours, and cleaned only here.
        unsafe { (self.0.cleanup)(self.1) }
    }
}

/// One `GET`. `allow` judges every address before it is connected to; `body` gets the status and
/// each piece of the answer, and ends the request by saying no.
pub(crate) fn get(
    ask: &Get,
    allow: &mut dyn FnMut(IpAddr) -> bool,
    body: &mut dyn FnMut(u32, &[u8]) -> bool,
) -> Result<Answer, Error> {
    let api = api()?;
    let failed = || Error::new("The request could not be made");
    let url = CString::new(ask.url).map_err(|_| failed())?;
    // SAFETY: a new handle.
    let easy = unsafe { (api.init)() };
    if easy.is_null() {
        return Err(failed());
    }
    let _handle = Handle(api, easy);
    let mut call = Call {
        api,
        easy,
        allow,
        body,
        stopped: false,
    };
    let call_ptr = (&raw mut call).cast::<c_void>();
    let protocol = if ask.secure { c"https" } else { c"http" };
    let bit: c_long = if ask.secure { 2 } else { 1 };
    let mut refused = false;
    // SAFETY: each option with the type curl's header gives it; the strings are copied or
    // outlive the request, and `call` outlives it.
    unsafe {
        macro_rules! set {
            ($option:expr, $value:expr) => {
                refused |= (api.set)(easy, $option, $value) != 0
            };
        }
        set!(URL, url.as_ptr());
        set!(USER_AGENT, c"Whirl".as_ptr());
        set!(FOLLOW, 0 as c_long);
        set!(NETRC, 0 as c_long);
        set!(VERIFY_PEER, 1 as c_long);
        set!(VERIFY_HOST, 2 as c_long);
        // HTTP/1.1, as on Windows.
        set!(HTTP_VERSION, 2 as c_long);
        set!(NO_SIGNAL, 1 as c_long);
        set!(CONNECT_TIMEOUT_MS, ask.connect_ms);
        if let Some(most) = ask.total_ms {
            set!(TIMEOUT_MS, most);
        }
        if let Some(seconds) = ask.silent_s {
            set!(LOW_SPEED_LIMIT, 1 as c_long);
            set!(LOW_SPEED_TIME, seconds);
        }
        if api.number >= NAMED_PROTOCOLS {
            set!(PROTOCOLS_TEXT, protocol.as_ptr());
            set!(REDIRECT_PROTOCOLS_TEXT, protocol.as_ptr());
        } else {
            set!(PROTOCOLS, bit);
            set!(REDIRECT_PROTOCOLS, bit);
        }
        if !ask.proxy {
            set!(PROXY, c"".as_ptr());
            set!(NO_PROXY, c"*".as_ptr());
        }
        set!(
            OPEN_SOCKET,
            open_socket as unsafe extern "C" fn(*mut c_void, c_int, *mut SocketAddress) -> c_int
        );
        set!(OPEN_SOCKET_DATA, call_ptr);
        set!(
            WRITE,
            write as unsafe extern "C" fn(*const u8, usize, usize, *mut c_void) -> usize
        );
        set!(WRITE_TO, call_ptr);
        // A library that does not take one of these is not used at all.
        if refused {
            return Err(Error::new(MISSING));
        }
        let code = (api.perform)(easy);
        let mut status: c_long = 0;
        (api.info)(easy, RESPONSE_CODE, &raw mut status);
        let text = |which: c_int| {
            let mut found: *const c_char = std::ptr::null();
            (api.info)(easy, which, &raw mut found);
            (!found.is_null())
                .then(|| CStr::from_ptr(found).to_string_lossy().into_owned())
                .filter(|text| !text.is_empty())
        };
        let location = text(REDIRECT_URL);
        let peer = text(PRIMARY_IP).and_then(|ip| ip.parse().ok());
        Ok(Answer {
            complete: code == 0 || call.stopped,
            status: status as u32,
            location,
            peer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library of the machine that runs the tests is one that can be used.
    #[test]
    fn the_system_has_a_libcurl_with_tls() {
        assert!(api().is_ok());
    }
}
