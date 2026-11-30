# Day-1 Workspace Scaffold

## Summary

Initialized the git repository (`main` plus a working `dev` branch) and scaffolded the
Rust project for the experimental native JavaScript compiler:

- Pinned the toolchain to Rust 1.100.1 and created a Cargo workspace (edition 2024,
  resolver 3).
- Added the 11 crates from GOAL.md §5. Each is a documented empty library; `cli`
  builds a `jsc` binary that only handles `--version` and `--help`.
- Pinned Oxc 0.160.0 and Inkwell 0.11.0 (`llvm23-1-prefer-dynamic`).
- Added the directory skeleton under `tests/`, `docs/` and `examples/`, plus the
  compatibility matrix, progress, testing and runtime-ABI placeholder docs, an ADR
  template, ADR-0001 (toolchain pins) and a week-1 research note.
- Added `scripts/coverage.sh` and installed cargo-llvm-cov 0.9.2 globally.
- Added a GitHub Actions CI workflow.

No compiler features were implemented.

## Rationale

This carries out the first part of GOAL.md §17 task 1 (workspace, toolchain lock,
CI, compatibility matrix) and the §4 week-one toolchain compatibility check. It
stays within the scope rules in §19.1: no traits, stubs or speculative abstractions.

Two deviations from the approved plan:

- Cargo 1.100 warns on unused dependencies and unused workspace dependencies. The
  project rules forbid suppressing warnings, so Oxc and Inkwell became
  dev-dependencies, exercised by `toolchain_compat` tests.
- `anyhow`, `thiserror`, `tempfile` and `oxc_ast` were removed until code needs them.

## Affected files

- **Created (repository):** `.gitignore`, `rust-toolchain.toml`, `Cargo.toml`,
  `Cargo.lock`, `README.md`.
- **Created (crates):**
  - `crates/{cli,frontend,semantics,ir,lowering,optimize,codegen,runtime-abi,runtime,diagnostics,test-harness}/Cargo.toml`
  - `src/lib.rs` in each library crate, and `crates/cli/src/main.rs`
  - `crates/cli/tests/cli.rs`
  - `crates/frontend/tests/toolchain_compat.rs`, `crates/codegen/tests/toolchain_compat.rs`
- **Created (docs):** `docs/compatibility.md`, `docs/runtime-abi.md`,
  `docs/testing.md`, `docs/progress.md`, `docs/adr/README.md`,
  `docs/adr/0000-template.md`, `docs/adr/0001-toolchain-and-dependency-pins.md`,
  `docs/research/week-01/toolchain-compat.md`.
- **Created (placeholders):** `.gitkeep` files in `tests/{fixtures,differential,integration,conformance,stress}`,
  `examples/` and `docs/architecture/`.
- **Created (tooling):** `scripts/coverage.sh`, `.github/workflows/ci.yml`.

## Verification

All commands were run locally on 2026-11-29.

- `cargo build --workspace`: success.
- `cargo build --workspace --release`: success.
- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: no warnings.
- `cargo test --workspace --locked`: 7 passed, 0 failed.
  - 3 CLI tests.
  - 2 Oxc compatibility tests.
  - 2 Inkwell/LLVM compatibility tests.
- `ldd` on the codegen compatibility test binary shows
  `libLLVM.so.23.1 => /usr/lib/libLLVM.so.23.1`.
- `ldd target/debug/jsc` shows no LLVM.
- `./target/debug/jsc --version` prints `jsc 0.0.0`.
- `scripts/coverage.sh` (cargo-llvm-cov 0.9.2) runs. It reports
  `crates/cli/src/main.rs` at 100% regions, functions and lines (3/3, 1/1, 3/3);
  branch coverage is not available on stable.

## Outstanding issues

- The CI workflow has not been run, because no remote is configured, and its YAML
  was not machine-validated (no parser available locally). Action versions use
  major tags, not SHAs.
- Nothing has been pushed yet, since there is no remote.
- Still undecided: project/binary name, license, Node oracle version, ECMAScript
  edition, Test262 revision, and branch-coverage strategy.
- The first commit (`efe2d64`) adds the workspace manifest before any crate exists,
  so that commit alone does not build. The commit after it does.
