# NativeJS (`njc`) — Native JavaScript Compiler

**NativeJS** (`njc`) is an experimental ahead-of-time compiler from a documented
subset of strict-mode JavaScript to native Linux x86-64 executables. See
[GOAL.md](GOAL.md) for the project charter and [docs/progress.md](docs/progress.md)
for current status.

> **Status:** Week 1 foundation complete — workspace scaffold, architecture ADRs, LLVM 23.1 ELF64 object/linking pipeline (`njc-codegen`), native/differential test harness (`njc-test-harness`), and 100% coverage gate. JavaScript frontend, IR, lowering, and runtime begin in Week 2.

## Prerequisites

- Rust toolchain pinned by [`rust-toolchain.toml`](rust-toolchain.toml)
  (installed automatically by `rustup`).
- LLVM **23.1** with `llvm-config` on `PATH` (shared library build is fine).
- `clang` (active native ELF linker driver).
- GNU `binutils` (`readelf`, `nm`) and `file` (for static ELF artifact verification in tests).
- Node.js **v26.13.1** on `PATH` (differential test oracle only; never linked into generated executables).
- Optional: `cargo-llvm-cov` 0.9.2 for coverage (`cargo install cargo-llvm-cov --version 0.9.2 --locked`).

## Build and test

```sh
cargo build --workspace --locked
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
scripts/coverage.sh
```

See [docs/testing.md](docs/testing.md) for details.

## Layout

```text
crates/      compiler, runtime and tooling crates (see GOAL.md §5)
tests/       fixtures, differential, integration, conformance, stress
docs/        architecture, ADRs, research notes, compatibility matrix
examples/    example programs
scripts/     developer scripts
```

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the full license text.
