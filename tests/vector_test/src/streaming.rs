// SPDX-License-Identifier: GPL-3.0-only
use bzip2::{BzDecoder, Decoder, Error, Progress, Status};
use std::io::{self, BufRead, BufReader, Cursor, ErrorKind, Read};

pub fn kernels() {
    for skip in 0..=9u8 {
        for width in 0..=49u8 {
            let expected = if skip < 8 && (1..=48).contains(&width) {
                let n = width.min(8 - skip);
                Some((n, skip + n, width - n))
            } else {
                None
            };
            assert_eq!(bz_steps::part(skip, width), expected);
        }
    }
    for n in [0, 1, 2, 18002, 18003, usize::MAX] {
        for i in [0, 49, 50, 51, 99, 100, 900099, 900100, usize::MAX] {
            assert_eq!(
                bz_steps::group(i, n),
                (n <= 18002 && i / 50 < n).then_some(i / 50)
            );
        }
    }
    for trees in 0..=7 {
        for rank in 0..=7 {
            for one in [true, false] {
                let r = rank + usize::from(one);
                assert_eq!(
                    bz_steps::unary(rank, trees, one),
                    ((2..=6).contains(&trees) && r < trees).then_some(r)
                );
            }
        }
    }
    assert_eq!(bz_steps::unary(usize::MAX, 6, true), None);
    for count in 0..=255u8 {
        let mut window = bz_window::Window::new(4 + count as usize);
        for _ in 0..4 {
            assert!(window.offer(33));
            assert!(!window.offer(66));
            assert_eq!(window.drain(&mut []), 0);
            let mut buf = [17, 17, 17];
            assert_eq!(window.drain(&mut buf), 1);
            assert_eq!(buf, [33, 17, 17]);
        }
        assert!(!window.finish());
        assert!(window.offer(count));
        for n in (1..=count as usize).rev() {
            assert_eq!(window.status(), (n, n));
            assert!(!window.finish());
            let mut x = [0];
            assert_eq!(window.drain(&mut x), 1);
            assert_eq!(x, [33]);
        }
        assert!(window.finish());
        assert_eq!(window.status(), (0, 0));
        assert!(!window.offer(1));
    }
}

fn trace(data: &[u8], wire: &[u8], input_width: usize, output_width: usize) {
    let mut d = Decoder::new(data.len());
    let mut pos = 0;
    let mut size = 0;
    let mut buf = vec![0; output_width + 1];
    assert!(!d.next_member());
    loop {
        let end = wire.len().min(pos + input_width);
        buf.fill(0xad);
        let p = d.step(&wire[pos..end], &mut buf[..output_width], end == wire.len());
        assert!(p.consumed <= end - pos && p.written <= output_width);
        assert_eq!(&buf[..p.written], &data[size..size + p.written]);
        assert!(buf[p.written..].iter().all(|&b| b == 0xad));
        pos += p.consumed;
        size += p.written;
        assert_eq!(
            (d.total_in(), d.total_out(), d.member_in(), d.member_out()),
            (pos, size, pos, size)
        );
        match p.status {
            Status::MemberEnd => break,
            Status::NeedInput => assert!(pos == end && end < wire.len()),
            Status::NeedOutput => assert_eq!(p.written, output_width),
            Status::Failed(e) => panic!("unexpected {e:?} at {pos} after {size} bytes"),
        }
        assert!(p.consumed > 0 || p.written > 0);
    }
    assert_eq!((pos, size), (wire.len(), data.len()));
    assert_eq!(
        d.step(wire, &mut buf, false),
        Progress {
            consumed: 0,
            written: 0,
            status: Status::MemberEnd
        }
    );
}

pub fn compare(data: &[u8], wire: &[u8], expected: &[u8]) {
    for (i, o) in [(1, 1), (7, 13), (257, 511)] {
        trace(data, wire, i, o);
    }
    let both = [wire, wire].concat();
    let mut d = BzDecoder::new(
        BufReader::with_capacity(7, Cursor::new(both.as_slice())),
        2 * data.len(),
    );
    let expected_in = u32::from_le_bytes(expected[..4].try_into().unwrap()) as usize;
    for member in 1..=2 {
        if member == 2 {
            assert!(d.next_member());
            assert_eq!((d.decoder().member_in(), d.decoder().member_out()), (0, 0));
        }
        let mut got = Vec::new();
        let mut buf = [0; 13];
        loop {
            let n = d.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, data);
        assert_eq!(d.decoder().total_in(), member * expected_in);
        assert_eq!(d.decoder().total_out(), member * data.len());
        assert_eq!(d.decoder().member_in(), expected_in);
        assert_eq!(d.decoder().member_out(), data.len());
    }
    let src = d.into_inner();
    assert_eq!(
        src.get_ref().position() as usize - src.buffer().len(),
        both.len()
    );

    let mut corrupt = wire.to_vec();
    corrupt[wire.len() - 2] ^= 1;
    for (bad, code) in [
        (&wire[..wire.len() - 1], expected[4]),
        (&corrupt[..], expected[5]),
    ] {
        let mut reader = BzDecoder::new(BufReader::with_capacity(7, bad), data.len());
        let err = reader.read_to_end(&mut Vec::new()).unwrap_err();
        let expected_kind = match code {
            1 => ErrorKind::UnexpectedEof,
            2 => ErrorKind::InvalidInput,
            _ => unreachable!(),
        };
        assert_eq!(err.kind(), expected_kind);
        assert_eq!(reader.decoder().total_in(), bad.len());
        assert_eq!(reader.read(&mut [0]).unwrap_err().kind(), expected_kind);
        assert!(!reader.next_member());
    }
}

// Consume a partial field, inject an interruption and forbid any source
// access after a single complete member has been supplied.
struct Guard<'a> {
    data: &'a [u8],
    calls: usize,
}
impl Read for Guard<'_> {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        panic!("expected fill_buf")
    }
}
impl BufRead for Guard<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.calls += 1;
        match self.calls {
            1 => Ok(&self.data[..3]),
            2 => Err(ErrorKind::Interrupted.into()),
            3 => Ok(self.data),
            _ => panic!("read beyond member"),
        }
    }
    fn consume(&mut self, n: usize) {
        self.data = &self.data[n..];
    }
}

pub fn boundaries(a: &[u8], many: &[u8], four: &[u8], eob51: &[u8]) {
    for bad in [false, true] {
        let mut wire = a.to_vec();
        if bad {
            wire[a.len() - 2] ^= 1;
        }
        let mut d = BzDecoder::new(
            Guard {
                data: &wire,
                calls: 0,
            },
            1,
        );
        assert_eq!(d.read(&mut []).unwrap(), 0);
        let mut buf = [0; 4];
        assert_eq!(d.read(&mut buf).unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!(d.decoder().total_in(), 3);
        assert_eq!(d.decoder().failure(), None);
        assert_eq!(d.read(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], 65);
        for _ in 0..2 {
            if bad {
                let err = d.read(&mut buf).unwrap_err();
                assert_eq!(err.kind(), ErrorKind::InvalidInput);
                assert_eq!(d.decoder().failure(), Some(Error::StreamChecksum));
            } else {
                assert_eq!(d.read(&mut buf).unwrap(), 0);
            }
        }
        assert_eq!(d.into_inner().calls, 3);
    }
    let pair = [many, a].concat();
    let mut d = Decoder::new(69);
    let first = d.step(&pair, &mut [], true);
    assert_eq!(first.status, Status::NeedOutput);
    assert_eq!(first.written, 0);
    assert!(first.consumed > 0 && first.consumed < many.len());
    assert_eq!(
        d.step(&pair[first.consumed..], &mut [], true),
        Progress {
            consumed: 0,
            written: 0,
            status: Status::NeedOutput
        }
    );
    let mut b = [0; 69];
    let end = d.step(&pair[first.consumed..], &mut b, true);
    assert_eq!(b, [65; 69]);
    assert_eq!(end.status, Status::MemberEnd);
    assert_eq!(first.consumed + end.consumed, many.len());
    assert!(d.next_member());
    let limit = d.step(a, &mut b, true);
    assert_eq!(limit.status, Status::Failed(Error::Limit));
    assert_eq!(d.total_out(), 69);
    assert_eq!(d.member_out(), 0);
    assert_eq!(
        d.step(a, &mut b, true),
        Progress {
            consumed: 0,
            written: 0,
            status: limit.status
        }
    );

    // Zero count is required and allowed when all four literals have filled the budget.
    trace(&[0x5a; 4], four, 1, 1);
    let mut d = Decoder::new(4);
    let mut out = [0; 4];
    assert_eq!(d.step(four, &mut out, true).status, Status::MemberEnd);
    assert_eq!(out, [0x5a; 4]);

    // Replace two unary zero selectors by a single legal rank 1 with
    // exactly the same encoded length. Both tables have identical codes.
    let invalid = super::field(eob51, 137 + 16 + 64 + 3, "00000000000000110");
    assert_eq!(super::decode(&invalid, 50), Err(Error::Format));

    for (i, error) in [
        (10, Error::BlockChecksum),
        (a.len() - 2, Error::StreamChecksum),
    ] {
        let mut bad = a.to_vec();
        bad[i] ^= 1;
        let mut d = Decoder::new(1);
        let mut out = [0; 3];
        let p = d.step(&bad, &mut out, true);
        assert_eq!(p.status, Status::Failed(error));
        assert_eq!(p.written, 1);
        assert_eq!(out, [65, 0, 0]);
        assert_eq!(p.consumed, d.total_in());
        assert_eq!(d.total_out(), 1);
        assert!(!d.next_member());
        assert_eq!(
            d.step(a, &mut out, false),
            Progress {
                consumed: 0,
                written: 0,
                status: p.status
            }
        );
    }
    let mut pair = Vec::from(a);
    pair.extend_from_slice(b"suffix");
    let mut one = BzDecoder::new(pair.as_slice(), 1);
    assert_eq!(one.read_to_end(&mut Vec::new()).unwrap(), 1);
    assert_eq!(one.into_inner(), b"suffix");
}
