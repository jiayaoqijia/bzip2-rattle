// SPDX-License-Identifier: GPL-3.0-only
use bzip2::{decode, decode_all, decode_prefix, Decoder, Error, Status};
fn main() {
    // A minimal one-symbol block generated in tests/oracle.
    let a = [
        0x42, 0x5a, 0x68, 0x31, 0x31, 0x41, 0x59, 0x26, 0x53, 0x59, 0x81, 0xb0, 0x2d, 0x8b, 0x0,
        0x0, 0x0, 0x4, 0x0, 0x20, 0x0, 0x20, 0x0, 0x20, 0xa0, 0x28, 0x62, 0xee, 0x48, 0xa7, 0xa,
        0x12, 0x10, 0x36, 0x5, 0xb1, 0x60,
    ];
    let pair = [a, a].concat();
    let (out, n) = decode_prefix(&pair, 1).unwrap();
    assert_eq!(out, b"A");
    assert_eq!(n, a.len());
    assert_eq!(decode(&pair, 2), Err(Error::Trailing));
    assert_eq!(decode_all(&pair, 1), Err(Error::Limit));
    let both = decode_all(&pair, 2).unwrap();
    assert_eq!(both, b"AA");
    let mut streaming = Decoder::new(2);
    let mut result = Vec::new();
    let mut unread = pair.as_slice();
    for member in 0..2 {
        if member == 1 {
            assert!(streaming.next_member());
        }
        loop {
            let mut byte = [0];
            let size = unread.len().min(3);
            let progress = streaming.step(&unread[..size], &mut byte, size == unread.len());
            unread = &unread[progress.consumed..];
            result.extend_from_slice(&byte[..progress.written]);
            match progress.status {
                Status::NeedInput | Status::NeedOutput => continue,
                Status::MemberEnd => break,
                Status::Failed(e) => panic!("discard this member: {e}"),
            }
        }
        assert_eq!(streaming.member_in(), a.len());
        assert_eq!(streaming.member_out(), 1);
    }
    assert_eq!(result, both);
    assert!(unread.is_empty());
    println!("Decoded two members, {} bytes each on the wire", n);
}
