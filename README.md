# bzip2-rattle

<img src="docs/logo.svg" width="88" alt="Encoded blocks expand into a byte sequence">

Decode one modern bzip2 stream or a sequence of adjacent streams in memory.
Supply the maximum combined output size. Each successfully returned stream
has passed both its block checksums and its combined checksum.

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

The [example](example/src/main.rs) decodes two 37-byte streams that each
represent a single letter A. Giving the combined decoder one byte of room
returns `Error::Limit`. Giving it two bytes returns `AA`.

| Function in `bzip2` | What reaches the caller |
| --- | --- |
| `decode(data, limit)` | Bytes of exactly one member. A trailing byte is an error. |
| `decode_prefix(data, limit)` | Decoded bytes and the compressed length of the first member, including its last partially used octet. |
| `decode_all(data, limit)` | Bytes of one or more members. Every member must succeed under a single shared output limit. |

All three take a byte slice and a `usize`. An empty compressed member is
valid. An empty slice contains no header and returns `Error::Truncated`.
Errors discard provisional bytes. See [the API](bzip2/src/lib.rs).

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
contract includes unchanged data on invalid indices. See
[SOUNDNESS.md](SOUNDNESS.md) for the models and proof boundary.

## What is tested

[The comparison](tests/oracle/src/main.rs) uses Rust bzip2 0.6.1 to encode
357 inputs across levels 1 through 9, including periodic, constant and
multiblock cases. Five hand-built members exercise a one-symbol alphabet,
the 18,002-selector storage boundary and a run whose fifth byte is a count.
Upstream decodes every member singly and doubled. The
[linked replay](tests/vector_test/src/main.rs) checks the same bytes,
lengths, limits, checksums and truncations. It also exercises malformed
pointers and trees. No equivalence to all upstream behavior is claimed.

## Missing coverage

Decoder only. No compression, incremental I/O traits, legacy randomized
blocks or API parity with the Rust crate. This profile requires complete
Huffman trees and a count after four equal bytes. Unused bits at the end
of the final octet are ignored. All declared selector indices are read
and checked, but only the first 18,002 are kept. The compressed input is
already in memory. An output limit alone cannot bound CPU or peak memory.

[Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) ·
[References and licenses](THIRD_PARTY.md) · [GPL-3.0-only](LICENSE)
