# Day 8 NativeJS runtime linkage

## Summary

Link generated objects and an explicitly selected Rust runtime archive
into Linux x86-64 GNU PIEs. Added native LLVM-to-Rust integration,
including version validation, a test-only panic probe, and stable and
nightly instrumentation.

## Rationale

Verify the ABI against real machine code and resolve the Week 1 archive,
interpreter, and profile-runtime risks before adding a JavaScript frontend.

## Affected files

- `crates/codegen` linker, error type, and linker tests
- `crates/test-harness/tests/native_runtime_abi.rs` and its probe fixture
- Workspace manifests and lockfile for internal dependency edges
- `docs/runtime-abi.md`, `docs/progress.md`, ADRs 0003–0005 and their
  index, and `docs/research/week-02/day8-runtime-abi-and-linking.md`

## Verification

From detached `d1c4346`, `cargo fmt --all --check`, locked Clippy with
warnings denied, locked debug and release builds, and
`cargo test --workspace --locked` passed. The latter ran 93 tests
(62 unit, 31 integration). The release-profile native suites passed 19
tests. The real ELF probe verified bit-exact tagged values, invalid
completion handling, and panic exit status 3 after build inputs were
removed. Stable and nightly coverage passed twice after stale-profile
probes. Raw combined counts were 1125/1125 lines, 132/132 functions,
1046/1046 regions, and 116/116 nightly branches. All 20 coverage gate
self-tests passed. Exact commands and per-crate counts are in the Day 8
research record.

## Outstanding issues

Day 8 remains local. Publishing, confirming the empirically verified
ABI and link flags, and starting Day 9 await maintainer authorization.
Runtime packaging and CLI archive discovery are future implementation
work.
