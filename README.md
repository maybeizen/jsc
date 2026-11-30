# jsc — Experimental Native JavaScript Compiler

An experimental ahead-of-time compiler from a documented subset of strict-mode
JavaScript to native Linux x86-64 executables. See [GOAL.md](GOAL.md) for the
project charter and [docs/progress.md](docs/progress.md) for current status.

> **Status:** day-1 scaffold. No compiler functionality exists yet.
> `jsc` is a placeholder name (it conflicts with JavaScriptCore tooling).

## Prerequisites

- Rust toolchain pinned by [`rust-toolchain.toml`](rust-toolchain.toml)
  (installed automatically by `rustup`).
- LLVM **23.1** with `llvm-config` on `PATH` (shared library build is fine).
- `clang` (future linker driver).
- Optional: `cargo-llvm-cov` 0.9.2 for coverage (`cargo install cargo-llvm-cov --version 0.9.2 --locked`).

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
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

Not yet chosen. Do not redistribute until a license is selected.
