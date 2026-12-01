# Day 8 runtime ABI prototype

## Summary

Defined the version 1 value layout and completion codes. Added the versioned
link marker, startup version check, and Rust panic containment. The runtime
builds as a Rust library and a static native archive.

## Rationale

The Week 2 linking and ABI spike needs a fixed contract that generated
callers and the Rust runtime can test independently.

## Affected files

- `crates/runtime-abi/src/lib.rs`
- `crates/runtime-abi/tests/unit/layout.rs`
- `crates/runtime/Cargo.toml`
- `crates/runtime/src/lib.rs`
- `crates/runtime/tests/unit/boundary.rs`
- `docs/runtime-abi.md`

## Verification

- `cargo test --locked -p njc-runtime-abi -p njc-runtime` passed all six tests.
- `cargo clippy --locked -p njc-runtime -p njc-runtime-abi --all-targets -- -D warnings`,
  Rustfmt checks for both libraries, and `git diff --check` passed.
- `cargo build --locked -p njc-runtime --release` built the static archive.
  `nm` confirmed the marker and startup symbol. A Clang PIE linked against
  the archive and exited 0 for a matching version and 3 with the expected
  diagnostic for a mismatch.
- Isolated stable and nightly package coverage runs met all measured
  production metrics. Runtime counts were 23/23 lines, 4/4 functions, and
  20/20 regions. Runtime ABI counts were 11/11 lines, 2/2 functions, and
  8/8 regions. Nightly measured 2/2 branches in each crate.

## Outstanding issues

Generated-code interoperation, panic propagation through generated frames,
and coverage collection from native subprocesses are part of the integrated
Week 2 verification.
