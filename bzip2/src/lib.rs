// SPDX-License-Identifier: GPL-3.0-only
//! Modern bzip2 decoding with a shared output budget. Streaming bytes
//! remain provisional until the member checksum has been checked.
mod huffman;
mod reader;
mod stream;
pub use reader::BzDecoder;
use stream::Bits;
pub use stream::{Decoder, Progress, Status};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Truncated,
    Header,
    Format,
    Randomized,
    BlockChecksum,
    StreamChecksum,
    Limit,
    Trailing,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "bzip2 member failed: {self:?}")
    }
}
impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

// Share the incremental implementation. Keep all provisional data private
// and discard it on any error in any requested member.
fn collect(input: &[u8], limit: usize, all: bool) -> Result<(Vec<u8>, usize)> {
    let mut decoder = Decoder::new(limit);
    let mut data = Vec::new();
    let mut buf = [0; 8192];
    loop {
        let step = decoder.step(&input[decoder.total_in()..], &mut buf, true);
        if let Status::Failed(err) = step.status {
            return Err(err);
        }
        data.try_reserve(step.written).map_err(|_| Error::Limit)?;
        data.extend_from_slice(&buf[..step.written]);
        match step.status {
            Status::MemberEnd if all && decoder.total_in() < input.len() => {
                decoder.next_member();
            }
            Status::MemberEnd => return Ok((data, decoder.total_in())),
            Status::NeedOutput => (),
            Status::NeedInput => return Err(Error::Truncated),
            Status::Failed(err) => return Err(err),
        }
    }
}

/// Decode one complete stream, returning its bytes and compressed length.
/// Unused bits in the final octet are ignored.
pub fn decode_prefix(input: &[u8], limit: usize) -> Result<(Vec<u8>, usize)> {
    collect(input, limit, false)
}

/// Require exactly one bzip2 stream.
pub fn decode(input: &[u8], limit: usize) -> Result<Vec<u8>> {
    let (out, n) = decode_prefix(input, limit)?;
    if n != input.len() {
        return Err(Error::Trailing);
    }
    Ok(out)
}

/// Require one or more concatenated streams. The limit covers all output.
pub fn decode_all(input: &[u8], limit: usize) -> Result<Vec<u8>> {
    Ok(collect(input, limit, true)?.0)
}
