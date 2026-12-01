# ADR 0001: Toolchain and dependency pins

- **Status:** Accepted
- **Date:** 2026-11-29
- **Owner:** maintainer (toolchain/workspace dependencies have a single owner per GOAL.md §19.3)

## Context

GOAL.md §4 requires stable Rust, Oxc for parsing, LLVM via a Rust binding such
as Inkwell, and clang as linker driver, with mutually compatible pinned
versions verified in a week-one spike. Measurements are in
[`docs/research/week-01/toolchain-compat.md`](../research/week-01/toolchain-compat.md).

The development host (CachyOS) ships LLVM 23.1.5 **as a shared library only**:
`llvm-config --shared-mode` reports `shared`, and the static component archives
(`libLLVM*.a`) are absent, so static linking is impossible without building LLVM.

## Alternatives

1. **Inkwell 0.11.0 + LLVM 23.1, dynamic linking (chosen).** Matches the system
   LLVM and rustc's bundled LLVM (both 23.1.5).
2. Inkwell + LLVM 23.1, static linking. Requires building LLVM from source or a
   vendored static distribution; heavier, no benefit at this stage.
3. Older LLVM (e.g. 22.1) via a separate install. Diverges from the host and
   from rustc's LLVM (relevant for coverage tooling); no benefit.
4. Direct `llvm-sys` without Inkwell. More unsafe code to own; rejected for now.

## Decision

| Component | Pin |
|---|---|
| Rust | `1.100.1` via `rust-toolchain.toml` (rustfmt, clippy, llvm-tools-preview) |
| Edition / resolver | 2024 / 3 |
| Oxc (`oxc_allocator`, `oxc_parser`, `oxc_span`) | `=0.160.0` (MSRV 1.98) |
| Inkwell | `=0.11.0`, features `llvm23-1-prefer-dynamic`, `target-x86` |
| llvm-sys (transitive) | 231.0.3 (locked in `Cargo.lock`) |
| System LLVM / clang | 23.1.x |
| clap | 4.6 |
| cargo-llvm-cov (dev tool) | 0.9.2 |

Exact `=` pins are used for Oxc and Inkwell because both make breaking changes
between minor releases. `Cargo.lock` is committed. Upgrades are explicit,
done by the dependency owner, and re-run the toolchain compatibility tests.

## Consequences

- The `njc` compiler binary will link `libLLVM.so.23.1` dynamically once
  `codegen` is a real dependency. **Generated executables never link LLVM.**
- Building requires LLVM 23.1 development files with `llvm-config` on `PATH`.
  CI must install LLVM 23 (e.g. apt.llvm.org on Ubuntu).
- Oxc's API differs from older docs/examples (e.g. `ParserReturn::diagnostics`
  replaced `errors`); consult the pinned source, not memory.
- Branch coverage via cargo-llvm-cov needs nightly; stable gives line/function/
  region coverage only (see `docs/testing.md`).

## Migration

None (initial decision). To upgrade: bump pins in the root `Cargo.toml` and
`rust-toolchain.toml`, update this ADR's table (or supersede it), and rerun the
verification commands below.

## Tests

- `crates/frontend/tests/toolchain_compat.rs`: pinned Oxc parses a strict
  script and reports a syntax error.
- `crates/codegen/tests/toolchain_compat.rs`: pinned Inkwell builds and
  verifies an LLVM module and initialises the x86-64 target machine.
- `cargo build --workspace` and `cargo build --workspace --release` succeed.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** All pinned toolchain and dependency versions (`Rust 1.100.1`, `edition = 2024`, `Oxc =0.160.0`, `Inkwell =0.11.0`, `llvm-sys 231.0.3`, system LLVM/clang `23.1.x`, `clap 4.6`, `cargo-llvm-cov 0.9.2`) and dynamic `libLLVM.so.23.1` linking for the compiler.
- **Provisional / contingent items:** None.
- **Evidence:** [`docs/research/week-01/toolchain-compat.md`](../research/week-01/toolchain-compat.md), [`docs/research/week-01/day6-adr-closeout.md`](../research/week-01/day6-adr-closeout.md), `crates/frontend/tests/toolchain_compat.rs`, `crates/codegen/tests/toolchain_compat.rs`, CI run `46529689244`.
