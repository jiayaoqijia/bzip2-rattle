// SPDX-License-Identifier: GPL-3.0-only
use super::{Decoder, Error, Status};
use std::io::{self, BufRead, Read};

/// Blocking adapter for one member. A borrowed BufRead retains the unread
/// suffix. Call next_member explicitly to start another member.
pub struct BzDecoder<R> {
    inner: R,
    decoder: Decoder,
}
impl<R: BufRead> BzDecoder<R> {
    pub fn new(reader: R, limit: usize) -> Self {
        Self {
            inner: reader,
            decoder: Decoder::new(limit),
        }
    }
    pub fn decoder(&self) -> &Decoder {
        &self.decoder
    }
    pub fn next_member(&mut self) -> bool {
        self.decoder.next_member()
    }
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: BufRead> Read for BzDecoder<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        // Never touch the source while output, a terminal error, or EOF
        // can already be returned. A later read reports any deferred failure.
        let mut p = self.decoder.step(&[], out, false);
        loop {
            if p.written != 0 {
                return Ok(p.written);
            }
            match p.status {
                Status::MemberEnd => return Ok(0),
                Status::NeedInput => {
                    let bytes = self.inner.fill_buf()?;
                    p = self.decoder.step(bytes, out, bytes.is_empty());
                    self.inner.consume(p.consumed);
                }
                Status::NeedOutput => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "no output progress",
                    ))
                }
                Status::Failed(error) => {
                    let kind = if error == Error::Truncated {
                        io::ErrorKind::UnexpectedEof
                    } else {
                        io::ErrorKind::InvalidInput
                    };
                    return Err(io::Error::new(kind, error));
                }
            }
        }
    }
}
