# NativeJS (`njc`) — Native JavaScript Compiler

**NativeJS** (`njc`) is an experimental ahead-of-time (AOT) compiler that translates standard strict-mode JavaScript into standalone native Linux x86-64 executables.

> **AI Experiment Notice:** This project is primarily an experiment with AI-assisted software engineering. AI tools are heavily used throughout its development—including architecture design, documentation, implementation, and testing.

## What Is the Goal?

The goal of NativeJS is to explore compiling ordinary JavaScript directly to native machine code—**without** bundling V8, SpiderMonkey, JavaScriptCore, QuickJS, or Node.js into the resulting binary.

Specifically, the project aims to:
- Accept **standard strict-mode JavaScript** (no custom dialect or mandatory type annotations).
- Preserve **ECMAScript observable semantics** for supported features (primitives, closures, objects, arrays, strings, promises, `async`/`await`, and garbage collection).
- Produce **standalone native Linux x86-64 binaries** linked against a small custom runtime written in Rust.
- Prioritize **correctness and a working end-to-end pipeline** over feature count.

For the full engineering charter and target scope, see [GOAL.md](GOAL.md).

## How It's Built

NativeJS is structured as a modular **Rust** Cargo workspace that compiles JavaScript through a multi-stage pipeline:

```text
JavaScript Source
  └─▶ Oxc Parser (syntax & source spans)
        └─▶ Semantics & Custom IR (scopes, captures, control flow)
              └─▶ LLVM 23.1 via Inkwell (optimization & x86-64 object emission)
                    └─▶ clang Linker + Custom Rust Runtime (njc-runtime)
                          └─▶ Standalone Linux x86-64 Executable
```

Key technology choices:
- **Parser:** [Oxc](https://oxc.rs/) (`oxc_parser`) for fast, spec-compliant JavaScript parsing.
- **Backend:** **LLVM 23.1** via [Inkwell](https://github.com/TheDan64/inkwell) targeting the Linux x86-64 SysV ABI, with `clang` as the native ELF linker driver.
- **Custom Runtime:** Written in Rust (`njc-runtime` and `njc-runtime-abi`), communicating with compiled JS code across a documented C-compatible ABI.
- **Verification:** A dedicated test harness (`njc-test-harness`) that validates generated ELF binaries (`readelf`, `nm`, `file`) and uses **Node.js** strictly as a differential test oracle—never linked into compiled programs.

## Current Status

NativeJS is in **early active development** (see [docs/progress.md](docs/progress.md) for detailed logs). The production compilation pipeline (`njc-frontend`, `njc-semantics`, `njc-ir`, `njc-lowering`, `njc-codegen`, `njc-runtime`, `njc-diagnostics`, and `njc-cli`) compiles the supported Week 2 strict-mode JavaScript subset (numeric arithmetic and `console.log(...)`) into standalone Linux x86-64 PIE ELF executables. Broader ECMAScript features (bindings, control flow, strings, arrays, objects, GC, closures, promises, async/await) are scheduled for upcoming milestones.

## Quick Start (Supported Week 2 Subset)

```sh
cargo build --workspace --locked
cd js-comp-test
../target/debug/njc build
./out/main
# Output: 42
```

Explicit CLI invocation and intermediate inspection:

```sh
../target/debug/njc build main.js -o out/main
../target/debug/njc build main.js --release -o out/main
../target/debug/njc check main.js
../target/debug/njc build main.js --emit ir
../target/debug/njc build main.js --emit llvm-ir
```

Generated executables link the custom NativeJS Rust runtime statically and depend only on standard Linux/glibc system libraries (no embedded JS engine, Node.js, or LLVM runtime).

## Prerequisites

- **Rust toolchain** pinned by [`rust-toolchain.toml`](rust-toolchain.toml) (installed automatically by `rustup`).
- **LLVM 23.1** with `llvm-config` on `PATH` (shared library build is fine).
- **`clang`** (native ELF linker driver).
- **GNU `binutils`** (`readelf`, `nm`) and **`file`** (for static ELF artifact verification in tests).
- **Node.js v26.13.1** on `PATH` (used only as a differential test oracle; never linked into generated executables).
- *Optional:* `cargo-llvm-cov` `0.9.2` for coverage checks (`cargo install cargo-llvm-cov --version 0.9.2 --locked`).

## Build and Test

```sh
cargo build --workspace --locked
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
scripts/coverage.sh
```

See [docs/testing.md](docs/testing.md) for more details on the test suite and coverage gate.

## Repository Layout

```text
crates/      Compiler, runtime, and tooling crates (see GOAL.md §5)
tests/       Fixtures, differential, integration, conformance, and stress tests
docs/        Architecture notes, ADRs, progress logs, and testing docs
examples/    Example JavaScript programs
scripts/     Developer and CI helper scripts
```

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the full license text.
