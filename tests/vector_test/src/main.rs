// SPDX-License-Identifier: GPL-3.0-only
mod streaming;
use bzip2::{decode, decode_all, decode_prefix, Error};

fn blob<'a>(input: &mut &'a [u8]) -> &'a [u8] {
    let (len, rest) = input.split_at(4);
    let (data, more) = rest.split_at(u32::from_le_bytes(len.try_into().unwrap()) as usize);
    *input = more;
    data
}
fn records() {
    for b in 0..=255u8 {
        for skip in 0..=9u8 {
            for n in 0..=9u8 {
                let want = if n > 0 && skip + n <= 8 {
                    Some(((b as u64) >> (8 - skip - n)) & ((1 << n) - 1))
                } else {
                    None
                };
                assert_eq!(bz_prefix::piece(b, skip, n), want);
            }
        }
    }
    for level in 0..=255u8 {
        let want = if level.is_ascii_digit() && level != b'0' {
            Some(100000 * (level - b'0') as usize)
        } else {
            None
        };
        assert_eq!(bz_layout::capacity(66, 90, 104, level), want);
    }
    assert_eq!(bz_runs::extend(899998, 1, true, 900000), Some((900000, 2)));
    assert_eq!(bz_runs::extend(899999, 1, true, 900000), None);
    assert_eq!(bz_runs::extend(usize::MAX, usize::MAX, false, 0), None);
    assert_eq!(bz_runs::emit(4, 4, 255, 254), None);
    assert_eq!(bz_runs::emit(4, 4, 255, 255), Some((4, 0, 255)));
    assert_eq!(bz_crc::join(0x12345678, 0xdeadcafe), 0xfac5660e);
    assert_eq!(
        !b"123456789"
            .iter()
            .fold(u32::MAX, |c, &b| bz_crc::byte(c, b)),
        0xfc891918
    );
    for i in 0..=256 {
        let mut xs: Vec<_> = (0..=255u8).collect();
        let mut expected = xs.clone();
        let got = bz_mtf::promote(&mut xs, i);
        if i < 256 {
            let v = expected.remove(i);
            expected.insert(0, v);
            assert_eq!(got, Some(v))
        } else {
            assert!(got.is_none())
        }
        assert_eq!(xs, expected);
    }
}

fn field(data: &[u8], pos: usize, bits: &str) -> Vec<u8> {
    let mut v = data.to_vec();
    for (n, b) in bits.bytes().enumerate() {
        let i = pos + n;
        let mask = 128 >> (i % 8);
        if b == b'1' {
            v[i / 8] |= mask;
        } else {
            v[i / 8] &= !mask;
        }
    }
    v
}

fn boundaries(empty: &[u8], a: &[u8], many: &[u8]) {
    assert_eq!(a.len(), 37);
    assert_eq!(decode(&field(a, 291, "11111"), 1).unwrap(), b"A");
    for (pos, bits) in [
        (136, "1"),        // origPtr past the last row
        (186, "0"),        // zero selectors
        (187, "11"),       // selector index equal to the number of trees
        (188, "00000"),    // initial width zero
        (188, "0000111"),  // decrease below one
        (188, "1010010"),  // increase above twenty
        (188, "00010000"), // incomplete tree
        (188, "00001000"), // oversubscribed
        (208, "11"),       // empty column
        (208, "10011"),    // four equal bytes with no count
    ] {
        assert_eq!(
            decode(&field(a, pos, bits), 100),
            Err(Error::Format),
            "{pos} {bits}"
        );
    }
    for (x, y) in [(empty, a), (a, empty)] {
        assert_eq!(decode_all(&[x, y].concat(), 1).unwrap(), b"A");
    }
    assert_eq!(
        decode_prefix(&[a, b"junk"].concat(), 1).unwrap(),
        (vec![65], a.len())
    );
    assert_eq!(decode_all(&[a, many].concat(), 70).unwrap(), vec![65; 70]);
    assert_eq!(decode_all(&[a, many].concat(), 69), Err(Error::Limit));
    assert_eq!(
        decode_all(&[a, &many[..many.len() - 1]].concat(), 70),
        Err(Error::Truncated)
    );
    let mut bad = many.to_vec();
    bad[10] ^= 1;
    assert_eq!(
        decode_all(&[a, &bad].concat(), 70),
        Err(Error::BlockChecksum)
    );
    assert_eq!(bz_crc::join(0x80000000, 0), 1);
}

fn main() {
    records();
    streaming::kernels();
    let file = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let mut input = file.as_slice();
    let mut cases = 0;
    let mut cuts = 0;
    let mut streams = Vec::new();
    while !input.is_empty() {
        let data = blob(&mut input);
        let wire = blob(&mut input);
        streams.push(wire);
        streaming::compare(data, wire, &input[..6]);
        input = &input[6..];
        let n = data.len();
        let result = decode(wire, n);
        assert_eq!(result.as_deref(), Ok(data), "record {cases} size {n}");
        if n > 0 {
            assert_eq!(decode(wire, n - 1), Err(Error::Limit));
            let mut corrupt = wire.to_vec();
            corrupt[10] ^= 1;
            assert_eq!(decode(&corrupt, n), Err(Error::BlockChecksum));
            corrupt[14] |= 128;
            assert_eq!(decode(&corrupt, n), Err(Error::Randomized));
        }
        let mut corrupt = wire.to_vec();
        let pos = corrupt.len() - 2;
        corrupt[pos] ^= 1;
        assert_eq!(decode(&corrupt, n), Err(Error::StreamChecksum));
        let doubled = [wire, wire].concat();
        assert_eq!(decode(&doubled, n), Err(Error::Trailing));
        let (prefix, consumed) = decode_prefix(&doubled, n).unwrap();
        assert_eq!(prefix, data);
        assert_eq!(consumed, wire.len());
        assert_eq!(decode_all(&doubled, n * 2).unwrap(), [data, data].concat());
        if n > 0 {
            assert_eq!(decode_all(&doubled, 2 * n - 1), Err(Error::Limit));
        }
        if wire.len() <= 120 {
            for end in 0..wire.len() {
                assert!(decode(&wire[..end], n).is_err());
                cuts += 1;
            }
        } else {
            assert!(decode(&wire[..wire.len() - 1], n).is_err());
            cuts += 1;
        }
        cases += 1;
    }
    assert_eq!(cases, 364);
    streaming::boundaries(streams[357], streams[361], streams[9], streams[363]);
    boundaries(streams[0], streams[357], streams[361]);
    // A malformed excess index must be rejected even outside the stored prefix.
    assert_eq!(
        decode(&field(streams[360], 187 + 18002, "11"), 1),
        Err(Error::Format)
    );
    // Trade one or two selectors for unary bits. Both tables stay aligned
    // even for a reader that incorrectly permits a third table index.
    let valid = field(streams[360], 172, "111111111111110");
    let invalid = field(streams[360], 172, "111111111111101");
    assert_eq!(decode(&field(&valid, 187 + 18002, "1"), 1).unwrap(), b"A");
    assert_eq!(
        decode(&field(&invalid, 187 + 18002, "11"), 1),
        Err(Error::Format)
    );
    println!("{cuts} truncated prefixes rejected");
    println!(
        "{} caller-buffer traces, {} buffered error comparisons",
        3 * cases,
        2 * cases
    );
    println!("{cases} passed, 0 failed");
}
