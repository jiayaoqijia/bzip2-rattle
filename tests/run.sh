#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
cargo run --manifest-path tests/oracle/Cargo.toml --locked >build/cases.bin
bazel-bin/tests/vector_test/vector_test build/cases.bin
