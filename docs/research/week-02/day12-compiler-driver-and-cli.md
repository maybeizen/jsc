# Week 2 Day 12 Research: Production Compiler Driver, Configuration, and Public CLI

Recorded 2026-12-01. Supports `GOAL.md` §§ 5, 6, 10, 16, 19.2, 21 and [`ADR 0002`](../../adr/0002-strict-script-scope-and-conformance.md)–[`ADR 0008`](../../adr/0008-coverage-and-ci-strategy.md).

## 1. Compiler Driver Ownership & Dependency Direction

- `GOAL.md` §5 assigns `crates/cli/` (`njc-cli`) to commands, configuration, and process orchestration.
- Adding a library target (`crates/cli/src/lib.rs`) alongside the thin binary entrypoint (`crates/cli/src/main.rs`) keeps compiler orchestration (`driver.rs`) and configuration (`config.rs`) completely independent of `clap` argument parsing (`cli.rs`) without adding an unnecessary 12th workspace crate.
- Dependency direction stays strictly acyclic: `njc-cli` depends on `njc-diagnostics`, `njc-frontend`, `njc-semantics`, `njc-ir`, `njc-lowering`, `njc-codegen`, `inkwell`, `oxc_allocator`, and `clap`. Neither `njc-runtime` nor `njc-ir` depends on `njc-cli`.

## 2. Zero-Dependency `njc.toml` Configuration

- `Cargo.lock` contains no `toml` parser crate. Implementing a strict, zero-dependency parser for the Week 2 `njc.toml` schema (`[project]`: `name`, `entry`; `[build]`: `output-dir`, `output-name`, `optimization`) avoids adding third-party dependencies, keeps `Cargo.lock` minimal, and reports exact 1-based line numbers for unknown sections, unknown keys, duplicate entries, and invalid optimization values.
- **Discovery & Precedence:**
  1. Explicit `--config <PATH>` (missing file is an error) or implicit `njc.toml` in CWD when present.
  2. Config paths (`project.entry`, `build.output-dir`) resolve relative to the directory containing `njc.toml`.
  3. Explicit CLI flags (`INPUT`, `-o/--output`, `--release`) override `njc.toml` defaults.

## 3. Runtime Archive Discovery & Coverage Subprocess Isolation

Verified empirically against `target/debug/`, `target/release/`, and `target/llvm-cov-branch/llvm-cov-target/debug/`:
- `cargo build --workspace` places `njc` and `libnjc_runtime.a` in the same profile directory (`target/debug/` or `target/release/`).
- Discovery priority:
  1. Explicit `CompileRequest.runtime_archive` (`--runtime-archive` + optional `--profiler-archive`).
  2. Environment variables `NJC_RUNTIME_ARCHIVE` + optional `NJC_PROFILER_ARCHIVE`.
  3. Sibling of the running `njc` binary (`current_exe().parent().join("libnjc_runtime.a")`).
- This works from any working directory (including `cd js-comp-test && ../target/debug/njc build` or `/tmp/...`), never hardcodes developer paths, never mixes debug/release profiles, and lets coverage tests explicitly supply an instrumented runtime archive + matching profiler archive so both the `njc` subprocess and generated ELF binaries write valid `LLVM_PROFILE_FILE` `.profraw` data.

## 4. Failure-Safe Artifact Publication & Exit Codes

- Pre-compilation validation rejects empty output paths, directory output paths, and output paths colliding with `input_path` or the loaded `njc.toml` (preventing source/config overwrite).
- Intermediate `.o` and staging outputs live inside a per-invocation unique temp directory (`PID + atomic counter`, cleaned up on `Drop`) for safe concurrent builds.
- On build failure, any pre-existing file at `output_path` is removed (`GOAL.md` §6 stale-binary policy) without touching unrelated files.
- **Exit codes:** `0` = success; `1` = compilation / backend / runtime-discovery / I/O error; `2` = invalid CLI arguments or invalid `njc.toml`; `3` = internal compiler error (`NJC-0900`).
