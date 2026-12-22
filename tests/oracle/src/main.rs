// SPDX-License-Identifier: GPL-3.0-only
use bzip2::{
    read::{BzDecoder, MultiBzDecoder},
    write::BzEncoder,
    Compression,
};
use std::io::{self, Read, Write};

fn blob(out: &mut impl Write, xs: &[u8]) {
    out.write_all(&(xs.len() as u32).to_le_bytes()).unwrap();
    out.write_all(xs).unwrap();
}
fn sample(out: &mut impl Write, xs: &[u8], level: u32) {
    let mut e = BzEncoder::new(Vec::new(), Compression::new(level));
    e.write_all(xs).unwrap();
    let wire = e.finish().unwrap();
    compare(out, xs, &wire);
}
fn compare(out: &mut impl Write, xs: &[u8], wire: &[u8]) {
    let mut y = Vec::new();
    BzDecoder::new(&wire[..]).read_to_end(&mut y).unwrap();
    assert_eq!(xs, y);
    let mut z = Vec::new();
    MultiBzDecoder::new(wire.chain(wire))
        .read_to_end(&mut z)
        .unwrap();
    assert_eq!(z, [xs, xs].concat());
    blob(out, xs);
    blob(out, wire);
    reader(out, xs, wire);
}
// One-symbol alphabet. The two complete code trees have widths [1,2,2].
// RUNA, EOB yields A. RUNA, RUNB, EOB yields AAAAA before the outer
// count is decoded, so its fifth A adds 65 further copies.
fn synthetic(out: &mut impl Write, count: usize, long: bool) {
    let message = vec![b'A'; if long { 69 } else { 1 }];
    let crc = checksum(&message);
    let run = if long { "01011" } else { "011" };
    let bits = format!(
        "{:032b}{:048b}{crc:032b}0{:024b}{:016b}{:016b}010{count:015b}{}{}{}{:048b}{crc:032b}",
        u32::from_be_bytes(*b"BZh1"),
        0x314159265359u64,
        0,
        0x0800,
        0x4000,
        "0".repeat(count),
        "0000101000".repeat(2),
        run,
        0x177245385090u64
    );
    pack(out, &message, bits);
}
fn checksum(message: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &b in message {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            let hi = crc >> 31;
            crc = (crc << 1) ^ (hi * 0x04c11db7);
        }
    }
    !crc
}
fn pack(out: &mut impl Write, message: &[u8], mut bits: String) {
    while bits.len() % 8 != 0 {
        bits.push('0');
    }
    let wire: Vec<u8> = bits
        .as_bytes()
        .chunks_exact(8)
        .map(|bs| bs.iter().fold(0, |a, &b| 2 * a + (b - b'0')))
        .collect();
    compare(out, message, &wire);
}
// Check the actual position inside a buffered source, including read-ahead.
// The second copy starts at the first unconsumed byte.
fn reader(out: &mut impl Write, xs: &[u8], wire: &[u8]) {
    use bzip2::bufread::BzDecoder;
    use std::io::{BufReader, Cursor, ErrorKind};
    let mut pair = [wire, wire].concat();
    let mut d = BzDecoder::new(BufReader::with_capacity(7, Cursor::new(pair.as_slice())));
    let mut got = Vec::new();
    let mut buf = [0; 13];
    loop {
        let n = d.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
    }
    assert_eq!(got, xs);
    assert_eq!(d.total_out(), xs.len() as u64);
    let consumed = d.total_in() as usize;
    let src = d.into_inner();
    assert_eq!(
        src.get_ref().position() as usize - src.buffer().len(),
        consumed
    );
    assert_eq!(consumed, wire.len());
    out.write_all(&(consumed as u32).to_le_bytes()).unwrap();

    pair[wire.len() - 2] ^= 1;
    for (bytes, expected) in [
        (&wire[..wire.len() - 1], ErrorKind::UnexpectedEof),
        (&pair[..wire.len()], ErrorKind::InvalidInput),
    ] {
        let mut bad = BzDecoder::new(BufReader::with_capacity(7, bytes));
        let err = bad.read_to_end(&mut Vec::new()).unwrap_err();
        assert_eq!(err.kind(), expected);
        assert_eq!(bad.total_in(), bytes.len() as u64);
        out.write_all(&[match err.kind() {
            ErrorKind::UnexpectedEof => 1,
            ErrorKind::InvalidInput => 2,
            _ => unreachable!(),
        }])
        .unwrap();
    }
}

// The BWT of 0,1,...,n-1 is n-1,0,...,n-2 with origin zero.
// All MTF ranks are positive: n-1 followed by 1 through n-1.
// EOB is therefore exactly the 50th or 51st Huffman symbol.
fn group_boundary(out: &mut impl Write, n: usize) {
    let data: Vec<u8> = (0..n as u8).collect();
    let crc = checksum(&data);
    let selectors = if n == 49 { 1 } else { 2 };
    let mask = if n == 49 { 0x8000 } else { 0xc000 };
    let short = 64 - (n + 2);
    let tree = format!(
        "00101{}100{}",
        "0".repeat(short),
        "0".repeat(n + 2 - short - 1)
    );
    let mut bits = format!(
        "{:032b}{:048b}{crc:032b}0{:024b}{:016b}{:048b}{mask:016b}010{selectors:015b}{}{tree}{tree}",
        u32::from_be_bytes(*b"BZh1"), 0x314159265359u64, 0, 0xf000,
        0xffffffffffffu64, "0".repeat(selectors)
    );
    for sym in std::iter::once(n).chain(2..=n + 1) {
        if sym < short {
            bits.push_str(&format!("{sym:05b}"));
        } else {
            bits.push_str(&format!("{:06b}", sym + short));
        }
    }
    bits.push_str(&format!("{:048b}{crc:032b}", 0x177245385090u64));
    pack(out, &data, bits);
}

fn main() {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut a = 0x97e4a2b6u32;
    let random: Vec<_> = (0..230_000)
        .map(|_| {
            a = a.wrapping_mul(1664525).wrapping_add(1013904223);
            (a >> 24) as u8
        })
        .collect();
    for level in 1..=9 {
        for n in [
            0, 1, 2, 3, 4, 5, 7, 31, 49, 50, 51, 254, 255, 256, 257, 511, 1024, 4097,
        ] {
            sample(&mut out, &random[..n], level);
            sample(&mut out, &vec![0x5a; n], level);
        }
        sample(&mut out, &(0..=255u8).collect::<Vec<_>>().repeat(4), level);
        sample(&mut out, &b"abababac".repeat(640), level);
        sample(&mut out, &vec![0; 260_000], level);
    }
    for n in [99980, 99981, 99982, 100000, 200001, 230000] {
        sample(&mut out, &random[..n], 1);
    }
    for n in [1, 18002, 18003, 32767] {
        synthetic(&mut out, n, false);
    }
    synthetic(&mut out, 1, true);
    group_boundary(&mut out, 49);
    group_boundary(&mut out, 50);
    out.flush().unwrap();
}
