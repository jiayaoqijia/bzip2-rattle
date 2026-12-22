# bzip2-rattle

<img src="docs/logo.svg" width="88" alt="Encoded blocks expand into a byte sequence">

Decode modern bzip2 members with caller-supplied buffers, a blocking
reader or a complete input slice. Set a maximum combined output size.
**Decoder only.** No encoder, randomized blocks or drop-in API parity.
Streaming bytes are provisional until the member checksum succeeds.

**Research preview.** Rattle checks selected operations. Rust coordinates
the decode loop, reverses the block sort and enforces the whole-output
policy. Those paths have tests only. There is no production audit. Use
controlled inputs with external memory and time limits.

## Quickstart

On x86-64 Linux, install Bazel 9.4.0, Rust and Cargo. Place
[Rattle at 3237c1496](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56)
beside this checkout so that `../rattle/rattle` contains its Bazel module.
From this repository's root, run the block below. Cargo needs network access
for the first download of the locked comparison packages.

```bash
bazel build //...
bazel-bin/example/example
./tests/run.sh
```

## Choose a boundary

The [example](example/src/main.rs) decodes two 37-byte members that each
represent a single letter A. It passes up to three input bytes at a time with
a one-byte output buffer. The same pair decoded in one call returns
`Error::Limit` with a budget of one byte and `AA` with a budget of two.

| Function in `bzip2` | What reaches the caller |
| --- | --- |
| `decode(data, limit)` | Bytes of exactly one member. A trailing byte is an error. |
| `decode_prefix(data, limit)` | Decoded bytes and the compressed length of the first member, including its last partially used octet. |
| `decode_all(data, limit)` | Bytes of one or more members. Every member must succeed under a single shared output limit. |

These [three functions](bzip2/src/lib.rs) take a byte slice and a `usize`.
An empty compressed member is valid. An empty slice contains no header and
returns `Error::Truncated`. Errors discard provisional bytes.

## Streaming

Use [`Decoder::new(limit)`](bzip2/src/stream.rs) and call
`step(input, output, eof)`. Each call reports `consumed`, `written` and
`status`. Remove exactly the consumed input prefix and inspect only the
written output prefix. The decoder retains no references to the slices.
Set `eof` on the final input slice and any retry of its unread suffix.

| Status | Next step |
| --- | --- |
| `NeedInput` | Supply more input. All supplied bytes were consumed. Pass an empty final slice with `eof = true` if the source ended. |
| `NeedOutput` | Give a nonempty output slice and the unread input suffix, which may be empty. |
| `MemberEnd` | Both checksum layers passed. Stop or call `next_member()` and pass the next member starting at the first unread byte. |
| `Failed(error)` | Counts still apply. Discard this member's output, including earlier chunks. The decoder cannot continue. |

An empty output buffer can still let the decoder consume a block or finish
a member. Repeated calls at an end or error report that status with zero
counts. `next_member()` succeeds only at a valid end. It resets
`member_in()` and `member_out()` while preserving `total_in()`,
`total_out()` and the remaining output budget. Input counts include
the final octet and its unused bits.

For blocking I/O, wrap a `BufRead` in [`BzDecoder::new(source, limit)`](bzip2/src/reader.rs).
Read to EOF with a nonempty buffer to check one member. A checksum error
discovered while producing bytes appears on the next read. The decoder
signals premature EOF with `UnexpectedEof` and other format or budget errors
with `InvalidInput`. Use `decoder().failure()` for the precise decoder error.
Underlying I/O errors are passed through separately.
Use `next_member()` to opt into another member or `into_inner()` to recover
the buffered source with any suffix still available.

Block sorting requires a complete intermediate column. The streaming path
retains a partial field, selector and Huffman state, a column of at most
900,000 bytes and at most one inverse map of 32-bit row indexes. It stores
a pending repetition as a byte and count. It never replays a compressed
prefix or accumulates all the expanded output. The slice functions collect
their results in memory.

```mermaid
flowchart LR
    A[BZh level] --> B[Block header]
    B --> C[Huffman groups]
    C --> D[Undo runs and move to front]
    D --> E[Reverse block sort]
    E --> F[Expand count bytes]
    F --> G[Block CRC]
    G -->|another block| B
    G --> H[Combined CRC]
    A -->|empty member| H
```

## What is proved

Rattle checks exact results for header and length decisions, selected bit
fields, canonical Huffman level and symbol arithmetic, move-to-front on
mutable slices, both run-length steps and CRC updates. The move-to-front
contract includes unchanged data on invalid indices. A checked output
window tracks partial runs and remaining budget, writing only the requested
prefix of a caller's slice. The bit cursor step, unary ranks and selector
changes every 50 symbols also have exact contracts. See
[SOUNDNESS.md](SOUNDNESS.md) for the models and proof boundary.

## What is tested

[The comparison](tests/oracle/src/main.rs) uses Rust bzip2 0.6.1 to encode
357 inputs across levels 1 through 9, including periodic, constant and
multiblock cases. Seven hand-built members exercise a one-symbol alphabet,
the 18,002-selector storage boundary, a run whose fifth byte is a count and
end codes at symbol 50 or 51. Upstream decodes every member singly and
doubled. Its buffered reader supplies compressed lengths and two error kinds
per fixture. The [linked replay](tests/vector_test/src/main.rs) checks the
same bytes, lengths, limits, checksums and truncations. Its
[stream tests](tests/vector_test/src/streaming.rs) run all 364 members
under three input and output schedules. They check deferred errors,
interruption, empty destinations and the exact unread suffix.

## Missing coverage

No compression, asynchronous reader or legacy randomized blocks.
This profile requires complete Huffman trees and a count after four equal
bytes. Unused bits at the end of the final octet are ignored.
All declared selector indices are read
and checked, but only the first 18,002 are kept. An output limit alone
cannot bound CPU or peak memory.

[Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) ·
[References and licenses](THIRD_PARTY.md) · [GPL-3.0-only](LICENSE)
