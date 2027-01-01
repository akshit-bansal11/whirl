//! sway 1.11 tells a new surface under a resting pointer nothing until the mouse moves. Its
//! documented command `seat * cursor move 0 0`, over its IPC socket, moves the pointer by
//! nothing, and the compositor then says where it is.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const COMMAND: &str = "seat * cursor move 0 0";

/// A `RUN_COMMAND` message of the i3 IPC protocol, which sway speaks.
fn message() -> Vec<u8> {
    let length = COMMAND.len() as u32;
    [
        b"i3-ipc".as_slice(),
        &length.to_ne_bytes(),
        &0u32.to_ne_bytes(),
        COMMAND.as_bytes(),
    ]
    .concat()
}

/// Does nothing on another compositor: only sway names its socket `SWAYSOCK`.
pub fn nudge() {
    let Some(path) = std::env::var_os("SWAYSOCK") else {
        return;
    };
    let sent = UnixStream::connect(path).and_then(|mut stream| {
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        stream.set_write_timeout(Some(Duration::from_millis(100)))?;
        stream.write_all(&message())?;
        // The head of the answer: a socket closed before it may lose the command.
        stream.read_exact(&mut [0; 14])
    });
    if sent.is_err() {
        tracing::warn!("sway did not answer");
    }
}
