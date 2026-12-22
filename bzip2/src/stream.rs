// SPDX-License-Identifier: GPL-3.0-only
use super::{huffman::Column, Error, Result};
use bz_window::Window;

/// A caller may replace both buffers after each call. Keep unread input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub consumed: usize,
    pub written: usize,
    pub status: Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// All supplied input was consumed. Supply more or signal EOF.
    NeedInput,
    /// Output fills the supplied slice. Resubmit any unconsumed input.
    NeedOutput,
    /// The member CRC succeeded. No octet of the next member was used.
    MemberEnd,
    /// Counts still apply. Discard provisional output for this member.
    Failed(Error),
}

// Only the current octet and an unfinished field survive input exhaustion.
pub(super) struct Bits {
    octet: u8,
    skip: u8,
    value: usize,
    have: u8,
}
impl Bits {
    fn new() -> Self {
        Self {
            octet: 0,
            skip: 8,
            value: 0,
            have: 0,
        }
    }

    pub(super) fn read(
        &mut self,
        input: &[u8],
        pos: &mut usize,
        width: u8,
    ) -> Result<Option<usize>> {
        while self.have < width {
            if self.skip == 8 {
                let Some(&byte) = input.get(*pos) else {
                    return Ok(None);
                };
                self.octet = byte;
                *pos += 1;
                self.skip = 0;
            }
            let (n, end, remaining) =
                bz_steps::part(self.skip, width - self.have).ok_or(Error::Format)?;
            let bits = bz_prefix::piece(self.octet, self.skip, n).ok_or(Error::Format)?;
            self.value = (self.value << n) | bits as usize;
            self.have = width - remaining;
            self.skip = end;
        }
        self.have = 0;
        Ok(Some(std::mem::take(&mut self.value)))
    }
}

/// One stable inverse row map. Periodic inputs may revisit rows, so count
/// traversed symbols independently of the current row.
struct Block {
    column: Vec<u8>,
    next: Vec<u32>,
    row: usize,
    remaining: usize,
    crc: u32,
}
impl Block {
    fn new(column: Vec<u8>, row: usize) -> Result<Self> {
        if row >= column.len() {
            return Err(Error::Format);
        }
        let mut first = [0usize; 257];
        for &b in &column {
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
        Ok(Self {
            remaining: column.len(),
            column,
            next,
            row,
            crc: u32::MAX,
        })
    }

    fn drain(
        &mut self,
        window: &mut Window,
        out: &mut [u8],
        written: &mut usize,
    ) -> Result<Option<u32>> {
        loop {
            if window.status().1 != 0 {
                if *written == out.len() {
                    return Ok(None);
                }
                let dst = &mut out[*written..];
                let n = window.drain(dst);
                for &b in &dst[..n] {
                    self.crc = bz_crc::byte(self.crc, b);
                }
                *written += n;
            } else if self.remaining != 0 {
                self.row = self.next[self.row] as usize;
                self.remaining -= 1;
                if !window.offer(self.column[self.row]) {
                    return Err(Error::Limit);
                }
            } else if !window.finish() {
                return Err(Error::Format);
            } else {
                return Ok(Some(!self.crc));
            }
        }
    }
}

enum Phase {
    Header,
    Marker,
    BlockCrc,
    Randomized,
    Row,
    Payload,
    Output(Block),
    StreamCrc,
    End,
    Failed(Error),
}

/// A resumable bzip2 decoder. The configured limit counts output across
/// members. Storage is independent of the total compressed and decoded sizes.
pub struct Decoder {
    phase: Phase,
    bits: Bits,
    cap: usize,
    want: u32,
    combined: u32,
    row: usize,
    column: Column,
    window: Window,
    limit: usize,
    total_in: usize,
    start_in: usize,
    start_out: usize,
}
impl Decoder {
    pub fn new(limit: usize) -> Self {
        Self {
            phase: Phase::Header,
            bits: Bits::new(),
            cap: 0,
            want: 0,
            combined: 0,
            row: 0,
            column: Column::default(),
            window: Window::new(limit),
            limit,
            total_in: 0,
            start_in: 0,
            start_out: 0,
        }
    }
    /// The sticky decode error, even if the reader has returned bytes
    /// before reporting it. Source I/O errors do not populate this field.
    pub fn failure(&self) -> Option<Error> {
        match self.phase {
            Phase::Failed(err) => Some(err),
            _ => None,
        }
    }
    pub fn total_in(&self) -> usize {
        self.total_in
    }
    pub fn total_out(&self) -> usize {
        self.limit - self.window.status().0
    }
    pub fn member_in(&self) -> usize {
        self.total_in - self.start_in
    }
    pub fn member_out(&self) -> usize {
        self.total_out() - self.start_out
    }

    /// Start another adjacent member only after MemberEnd. This resets
    /// the member counters and checksum, preserving totals and output budget.
    pub fn next_member(&mut self) -> bool {
        if !matches!(self.phase, Phase::End) {
            return false;
        }
        self.start_in = self.total_in;
        self.start_out = self.total_out();
        self.combined = 0;
        self.bits = Bits::new();
        self.phase = Phase::Header;
        true
    }

    /// Advance until a buffer is needed, this member ends or an error occurs.
    /// Set eof on the last input, including its unread suffix on retries.
    /// MemberEnd and Failed repeat with no further progress. Only MemberEnd
    /// permits next_member. All bytes before MemberEnd are provisional.
    pub fn step(&mut self, input: &[u8], out: &mut [u8], eof: bool) -> Progress {
        let mut consumed = 0;
        let mut written = 0;
        let available = input.len().min(usize::MAX - self.total_in);
        let result = self.advance(&input[..available], &mut consumed, out, &mut written);
        self.total_in += consumed;
        let status = match result {
            Ok(Status::NeedInput) if available < input.len() => Status::Failed(Error::Limit),
            Ok(Status::NeedInput) if eof => Status::Failed(Error::Truncated),
            Ok(status) => status,
            Err(err) => Status::Failed(err),
        };
        if let Status::Failed(err) = status {
            self.phase = Phase::Failed(err);
            self.column = Column::default();
        }
        Progress {
            consumed,
            written,
            status,
        }
    }

    fn advance(
        &mut self,
        input: &[u8],
        pos: &mut usize,
        out: &mut [u8],
        written: &mut usize,
    ) -> Result<Status> {
        use Phase::*;
        loop {
            let width = match &mut self.phase {
                End => return Ok(Status::MemberEnd),
                Failed(err) => return Err(*err),
                Payload => {
                    let Some(column) = self.column.poll(&mut self.bits, input, pos, self.cap)?
                    else {
                        return Ok(Status::NeedInput);
                    };
                    self.column = Column::default();
                    self.phase = Output(Block::new(column, self.row)?);
                    continue;
                }
                Output(block) => {
                    let Some(got) = block.drain(&mut self.window, out, written)? else {
                        return Ok(Status::NeedOutput);
                    };
                    if got != self.want {
                        return Err(Error::BlockChecksum);
                    }
                    self.combined = bz_crc::join(self.combined, got);
                    self.phase = Marker;
                    continue;
                }
                Header | BlockCrc | StreamCrc => 32,
                Marker => 48,
                Row => 24,
                Randomized => 1,
            };
            let Some(value) = self.bits.read(input, pos, width)? else {
                return Ok(Status::NeedInput);
            };
            self.phase = match self.phase {
                Header => {
                    let [b, z, h, level] = (value as u32).to_be_bytes();
                    self.cap = bz_layout::capacity(b, z, h, level).ok_or(Error::Header)?;
                    Marker
                }
                Marker => match bz_layout::marker(value as u64) {
                    1 => BlockCrc,
                    2 => StreamCrc,
                    _ => return Err(Error::Format),
                },
                BlockCrc => {
                    self.want = value as u32;
                    Randomized
                }
                Randomized if value != 0 => return Err(Error::Randomized),
                Randomized => Row,
                Row => {
                    if value >= self.cap {
                        return Err(Error::Format);
                    }
                    self.row = value;
                    Payload
                }
                StreamCrc => {
                    if value as u32 != self.combined {
                        return Err(Error::StreamChecksum);
                    }
                    End
                }
                _ => return Err(Error::Format),
            };
        }
    }
}
