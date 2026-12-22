// SPDX-License-Identifier: GPL-3.0-only
//! Bounded bzip2 decoding. Rust coordinates the checked Rattle operations.
mod huffman;
use huffman::column;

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
type Result<T> = std::result::Result<T, Error>;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    skip: u8,
}
impl Reader<'_> {
    fn read(&mut self, mut width: u8) -> Result<usize> {
        let mut value = 0;
        while width > 0 {
            let n = width.min(8 - self.skip);
            let byte = *self.data.get(self.pos).ok_or(Error::Truncated)?;
            let v = bz_prefix::piece(byte, self.skip, n).ok_or(Error::Format)?;
            value = (value << n) | v as usize;
            width -= n;
            self.skip += n;
            if self.skip == 8 {
                self.pos += 1;
                self.skip = 0;
            }
        }
        Ok(value)
    }
}

fn output(column: &[u8], mut row: usize, dst: &mut Vec<u8>, limit: usize) -> Result<u32> {
    if row >= column.len() {
        return Err(Error::Format);
    }
    // Stable counting sort builds the map from the sorted first column
    // to rows of the last column. Periodic inputs can visit a row twice.
    let mut first = [0usize; 257];
    for &b in column {
        first[b as usize + 1] += 1;
    }
    for i in 1..257 {
        first[i] += first[i - 1];
    }
    let mut next = vec![0u32; column.len()];
    for (i, &b) in column.iter().enumerate() {
        let slot = &mut first[b as usize];
        next[*slot] = i as u32;
        *slot += 1;
    }
    let (mut last, mut streak, mut crc) = (0, 0, u32::MAX);
    for _ in 0..column.len() {
        row = next[row] as usize;
        let (b, k, n) =
            bz_runs::emit(last, streak, column[row], limit - dst.len()).ok_or(Error::Limit)?;
        dst.try_reserve(n).map_err(|_| Error::Limit)?;
        for _ in 0..n {
            dst.push(b);
            crc = bz_crc::byte(crc, b);
        }
        last = b;
        streak = k;
    }
    if streak == 4 {
        return Err(Error::Format);
    }
    Ok(!crc)
}

fn stream(input: &[u8], dst: &mut Vec<u8>, limit: usize) -> Result<usize> {
    let [b, z, h, level, ..] = *input else {
        return Err(Error::Truncated);
    };
    let cap = bz_layout::capacity(b, z, h, level).ok_or(Error::Header)?;
    let mut bits = Reader {
        data: input,
        pos: 4,
        skip: 0,
    };
    let mut combined = 0;
    loop {
        match bz_layout::marker(bits.read(48)? as u64) {
            1 => {
                let want = bits.read(32)? as u32;
                if bits.read(1)? != 0 {
                    return Err(Error::Randomized);
                }
                let row = bits.read(24)?;
                if row >= cap {
                    return Err(Error::Format);
                }
                let bytes = column(&mut bits, cap)?;
                let got = output(&bytes, row, dst, limit)?;
                if got != want {
                    return Err(Error::BlockChecksum);
                }
                combined = bz_crc::join(combined, got);
            }
            2 => {
                if bits.read(32)? as u32 != combined {
                    return Err(Error::StreamChecksum);
                }
                return Ok(bits.pos + usize::from(bits.skip != 0));
            }
            _ => return Err(Error::Format),
        }
    }
}

/// Decode one complete stream, returning its bytes and compressed length.
/// Unused bits in the final octet are ignored.
pub fn decode_prefix(input: &[u8], limit: usize) -> Result<(Vec<u8>, usize)> {
    let mut dst = Vec::new();
    let consumed = stream(input, &mut dst, limit)?;
    Ok((dst, consumed))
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
pub fn decode_all(mut input: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut dst = Vec::new();
    loop {
        let consumed = stream(input, &mut dst, limit)?;
        input = &input[consumed..];
        if input.is_empty() {
            return Ok(dst);
        }
    }
}
