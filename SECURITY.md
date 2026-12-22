# Security

This research decoder has no production audit. Use synthetic or trusted
inputs with a small explicit output budget. Cap compressed input, memory,
time and concurrency separately. A long series of empty members can
consume significant processing time with no output. The output budget
excludes temporary storage, capacity rounding and allocation failures.
A checksum cannot authenticate data.

A streaming read can return bytes before a later block or member checksum
fails. Keep output provisional until `MemberEnd` or a successful blocking
EOF on a nonempty destination. A zero-byte read into an empty destination
does not confirm anything. On error discard earlier output for that member
and any bytes in the failed step. To require one atomic result across many
members, use `decode_all` or stage the output separately.

Use `decode` when trailing bytes must cause rejection. With `decode_prefix`
the caller must decide what to do with remaining input. Treat decoded
bytes as data. Never execute them or infer trusted filenames from them.

Report suspected vulnerabilities through GitHub private vulnerability
reporting. Include a minimal non-sensitive reproducer, revision, build
details, expected behavior and impact. Keep private data and sensitive
reports out of public issues. No supported production release exists.
