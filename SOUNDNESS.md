# What the checker establishes

Each Rattle library targets x86-64 Linux. The contracts compare successful
and rejected operations to explicit AnTT models. They also ask for bounds
and preservation properties where other routines rely on them.

| Library | Checked behavior | Caller responsibility |
| --- | --- | --- |
| [Layout](bz_layout/specs/Lib.antt) | ASCII header and level, signatures, alphabet and tree dimensions, selector storage cap, length deltas | Validate all unary indices even when the stored vector is full |
| [Prefix codes](bz_prefix/specs/Lib.antt) | MSB-first pieces, next first code and symbol base, index of a code within a level | Supply the correct bound and counts, keep symbols in canonical order and check completeness |
| [Move to front](bz_mtf/specs/Lib.antt) | Exact selected byte, stable order of all others, length preservation, unchanged slice on failure | Use unary selector rank directly and subtract one for a non-run payload symbol |
| [Runs](bz_runs/specs/Lib.antt) | Exact RUNA and RUNB accumulation and doubling, next output byte and bounded expansion after four equal literals | Choose the correct remaining budget at each stage, flush runs and require a final count byte |
| [CRC](bz_crc/specs/Lib.antt) | High-bit-first register recurrence, eight steps per byte, rotate and XOR for the combined CRC | Initialize and complement block registers, consume every output byte and compare both checksum layers |
| [Cursor and groups](bz_steps/specs/Lib.antt) | Exact octet consumption and residual field width, unary rank, selector index and group interval | Supply the correct field width and count every symbol including RUNA, RUNB and the end code |
| [Output window](bz_window/specs/Lib.antt) | Exact pending run, byte and streak, prefix fill with unchanged suffix, conservation of budget and pending count, block completion | Supply inverse-sorted bytes in order, checksum every written byte, finish each block and retain the same window across members |

## Why two bounds matter

The level limits the size of the block before the last decoding step.
Five copies of the byte 65 after reversing the block sort expand to 69
copies. The fifth byte is a count. The budget on `emit` therefore measures
remaining space in the caller's final output. The budget on `extend`
measures remaining space in the intermediate column. Rust supplies the
intermediate limit and constructs the output window with the user's budget.

`Window::offer` refuses another symbol while copies are pending. It checks
the full expansion against the remaining budget before accepting a count.
`drain` writes the minimum of pending count and slice length for a valid
window. Both pending copies and budget decrease by the number written.
`finish` refuses outstanding copies or a missing count byte. Success resets
the history for the next block and preserves the budget. This describes
individual transitions, with no global proof of the caller's sequence.

## Evidence and limits

The [original eleven substitutions](evidence/controls.tsv) produced open
return obligations. All [eight additional changes](evidence/stream-controls.tsv)
to the streaming operations also left exact return goals open. These include
writing past the requested prefix and losing a partially written run.
Each changes a value or a decision under the same specification. To repeat
a check, replace the indicated original text once in a clean worktree and build the affected directory's default
target. Inspect the failing goal before restoring it. A syntax error or an
interrupted run says nothing about the postcondition.

The [bitstream driver](bzip2/src/stream.rs), [blocking reader](bzip2/src/reader.rs),
[slice API](bzip2/src/lib.rs), [table assembly](bzip2/src/huffman.rs),
inverse block sort, file boundaries, allocation and checksums as applied to
a whole stream are tested. The proofs establish neither equivalence to the
Rust package nor a resource bound on the driver. They depend on the written
models, Rattle and its libraries, the checking and compilation toolchains,
and the execution environment. Errors in the models remain possible.
