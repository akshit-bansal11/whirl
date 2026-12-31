//! The WinHTTP request of a download, and Windows' own SHA-256.

use std::io::Read;

use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::{NOT_SAVED, Reply, TIMEOUT_MS, UNREACHED};
use crate::Error;
use crate::item_icon::web::Address;

struct Handle(*mut std::ffi::c_void);

impl Handle {
    fn new(handle: *mut std::ffi::c_void) -> Result<Self, Error> {
        if handle.is_null() {
            Err(Error::new(UNREACHED))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: ours, and closed only here.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// An answer that is being read. The fields close in this order.
pub(super) struct Body {
    request: Handle,
    _server: Handle,
    _session: Handle,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let mut got = 0;
        // SAFETY: the buffer is given with its length.
        unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut got,
            )
        }
        .map_err(std::io::Error::other)?;
        Ok(got as usize)
    }
}

/// One `GET`.
pub(super) fn send(address: &Address) -> Result<Reply, Error> {
    let failed = |_| Error::new(UNREACHED);
    // SAFETY: WinHTTP calls on handles owned here, in the order they are made, with buffers of
    // the sizes given.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Whirl"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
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
        let request = Handle::new(WinHttpOpenRequest(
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
        // No redirect is followed by Windows: each address is checked here.
        for (option, value) in [
            (
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_COOKIES
                    | WINHTTP_DISABLE_AUTHENTICATION
                    | WINHTTP_DISABLE_REDIRECTS,
            ),
            (
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
            ),
        ] {
            WinHttpSetOption(Some(request.0), option, Some(&value.to_ne_bytes()))
                .map_err(failed)?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(failed)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(failed)?;
        let mut status = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(failed)?;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            // GitHub's addresses of release files carry a long signature.
            let mut to = vec![0u16; 8192];
            let mut size = (to.len() * 2) as u32;
            WinHttpQueryHeaders(
                request.0,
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
            return Err(Error::new(format!(
                "The server did not give the file (status {status})."
            )));
        }
        Ok(Reply::Body(Body {
            request,
            _server: server,
            _session: session,
        }))
    }
}

pub(super) struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    pub(super) fn new() -> Result<Self, Error> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: the pseudo handle of SHA-256, and Windows keeps the object.
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))?;
        Ok(Self(handle))
    }

    pub(super) fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        // SAFETY: an open hash and a slice.
        unsafe { BCryptHashData(self.0, bytes, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))
    }

    pub(super) fn end(self) -> Result<[u8; 32], Error> {
        let mut sum = [0; 32];
        // SAFETY: an open hash and room for its result.
        unsafe { BCryptFinishHash(self.0, &mut sum, 0) }
            .ok()
            .map_err(|_| Error::new(NOT_SAVED))?;
        Ok(sum)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // SAFETY: ours, and destroyed only here.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

