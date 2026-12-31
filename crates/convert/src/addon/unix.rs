//! The libcurl request of a download, and SHA-256.

use std::io::Read;
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread;

use sha2::Digest;

use super::{Reply, TIMEOUT_MS, UNREACHED};
use crate::Error;
use crate::curl::{self, Answer, Get};
use crate::item_icon::web::{Address, whole};

/// What the thread of a request says.
enum Said {
    Piece(Vec<u8>),
    End(Result<Answer, Error>),
}

/// An answer that is being read: curl runs on a thread of its own and hands the pieces over.
pub(super) struct Body {
    said: Receiver<Said>,
    piece: Vec<u8>,
    at: usize,
    ended: bool,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let cut = || std::io::Error::other("cut");
        while self.at == self.piece.len() {
            if self.ended {
                return Ok(0);
            }
            match self.said.recv().map_err(|_| cut())? {
                Said::Piece(piece) => (self.piece, self.at) = (piece, 0),
                Said::End(Ok(answer)) if answer.complete => self.ended = true,
                Said::End(_) => return Err(cut()),
            }
        }
        let got = buffer.len().min(self.piece.len() - self.at);
        buffer[..got].copy_from_slice(&self.piece[self.at..self.at + got]);
        self.at += got;
        Ok(got)
    }
}

/// One `GET`.
pub(super) fn send(address: &Address) -> Result<Reply, Error> {
    let url = whole(address);
    let secure = address.secure;
    let (say, said) = sync_channel(4);
    // It ends by itself: a reader that is gone refuses the next piece.
    thread::spawn(move || {
        let ask = Get {
            url: &url,
            secure,
            // A test's server is on this machine, with no proxy in between.
            proxy: secure,
            connect_ms: TIMEOUT_MS.into(),
            total_ms: None,
            silent_s: Some((TIMEOUT_MS / 1000).into()),
        };
        let answer = curl::get(
            &ask,
            // As on Windows, where the hosts and their certificates decide: through a proxy the
            // address is the proxy's.
            &mut |_| true,
            &mut |status, bytes| match status {
                200 => say.send(Said::Piece(bytes.to_vec())).is_ok(),
                // A redirect is read to its end, or curl does not say where it leads.
                _ => (300..400).contains(&status),
            },
        );
        let _ = say.send(Said::End(answer));
    });
    let body = |said, piece, ended| {
        Ok(Reply::Body(Body {
            said,
            piece,
            at: 0,
            ended,
        }))
    };
    match said.recv().map_err(|_| Error::new(UNREACHED))? {
        Said::Piece(piece) => body(said, piece, false),
        Said::End(answer) => {
            let answer = answer?;
            match (answer.status, answer.location) {
                (301 | 302 | 303 | 307 | 308, Some(to)) => Ok(Reply::Redirect(to)),
                (200, _) if answer.complete => body(said, Vec::new(), true),
                (0 | 200, _) => Err(Error::new(UNREACHED)),
                (status, _) => Err(Error::new(format!(
                    "The server did not give the file (status {status})."
                ))),
            }
        }
    }
}

pub(super) struct Sha256(sha2::Sha256);

impl Sha256 {
    pub(super) fn new() -> Result<Self, Error> {
        Ok(Self(sha2::Sha256::new()))
    }

    pub(super) fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.0.update(bytes);
        Ok(())
    }

    pub(super) fn end(self) -> Result<[u8; 32], Error> {
        Ok(self.0.finalize().into())
    }
}
