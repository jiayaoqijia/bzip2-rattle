---
name: bzip2-rattle
description: Use the bounded bzip2 decoder, inspect member boundaries, or work on its Rattle move-to-front, Huffman, run and CRC contracts.
license: GPL-3.0-only
---

# Working with bzip2-rattle

Read the [profile](../../README.md) and [proof scope](../../SOUNDNESS.md).
Use the `bzip2_rattle` module and `//bzip2:bzip2` Rust adapter for full
members. Use the individual Rattle libraries for checked operations.

Choose `decode` for a single member, `decode_all` for concatenation, or
`decode_prefix` for framing. Pass a reviewed maximum output size. Handle
every error and check the returned consumed length before advancing.
Keep CPU and process memory limits independent. No encoder, legacy
randomization or incremental reader is available.

Run the quickstart on x86-64 Linux. Require a successful `bazel build //...`
and inspect the linked replay totals. Preserve all contracts. Report the
tested Rust coordination separately from the proved operations. Use only
small synthetic inputs and keep private data out of logs.
