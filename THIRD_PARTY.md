# References and licenses

Original implementation and tests in this repository are GPL-3.0-only.
The bitstream description and upstream packages are reference material.
No upstream decoder source is included.

- [bzip2 manual](https://sourceware.org/bzip2/manual/manual.html) for stream conventions.
- [Joe Tsai's format description](https://github.com/dsnet/compress/blob/master/doc/bzip2-format.pdf) for bit fields, block coding and run lengths.
- [Wuffs format notes](https://github.com/google/wuffs/blob/main/std/bzip2/README.md) for a worked example.
- The separate [test oracle](tests/oracle/Cargo.lock) uses
  [bzip2 0.6.1](https://crates.io/crates/bzip2/0.6.1) under MIT or Apache-2.0
  and [libbz2-rs-sys 0.2.8](https://crates.io/crates/libbz2-rs-sys/0.2.8)
  under bzip2-1.0.6. Cargo fetches these for comparison. They are absent from
  the decoder's Bazel dependencies.
- [Rattle](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56)
  supplies the external compiler and libraries under their own terms.
