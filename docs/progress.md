# Progress

## Current state

- **Date:** 2026-11-30
- **Week:** 1 (Week 1 checkpoint reached; stopping pending maintainer review before Week 2)
- **Active milestone:** Weeks 1–2 — toolchain spike, workspace, parser, ABI prototype, CLI, CI
- **Milestone gate:** not passed (Week 1 research, ADRs, CI verification, and LLVM→ELF PoC complete; Weeks 1–2 exit gate requires ADR acceptance and the Week 2 JS parser → LLVM → ELF arithmetic+print program)

## Completed (with evidence)

- Day-1 scaffold: git repository (`main`, `dev`), pinned toolchain (`1.100.1`),
  Cargo workspace with the 11 crates from `GOAL.md` §5, docs skeleton,
  coverage script, CI workflow.
  - Toolchain compatibility tests pass for Oxc `0.160.0` and Inkwell `0.11.0` /
    LLVM `23.1.5`. See `ADR-0001` and `docs/research/week-01/toolchain-compat.md`.
- Project rebrand to **NativeJS** (`njc` — Native JavaScript Compiler): updated
  documentation, charter, binary name, and workspace crate prefix from `jsc` to
  `njc`.
- GitHub Actions `CI` verified green on `origin/dev`:
  - Run `46347300908` (cold cache): `success` in `1m27s` (`fmt` 22s, `clippy + test` 85s).
  - Run `46348318081` (warm `Swatinem/rust-cache@v2`): `success` in `57s` (`fmt` 21s, `clippy + test` 53s; `ubuntu-24.04` + LLVM `23.1.6` via `apt.llvm.org`).
- Week 1 research notes (`docs/research/week-01/`):
  - `strict-scope-and-test262.md` (ECMA-262, Oxc `0.160.0` `SourceType::script()`, Node `v26.13.1` differential oracle, Test262 harness design)
  - `llvm-object-and-elf.md` (Inkwell `0.11.0` / LLVM 23.1 New Pass Manager, SysV AMD64 PIC/PIE, `clang` linking, native ELF verification)
  - `runtime-abi-gc-async.md` (tagged `JsValue` ABI, explicit completion propagation, shadow-stack mark/sweep GC, native async state machines)
  - `coverage-and-ci.md` (CI timings/gaps, `cargo-llvm-cov 0.9.2` flags, subprocess `LLVM_PROFILE_FILE`, verified `--branch` nightly failure on stable `1.100.1`)
- Proposed Week 1 ADRs (`docs/adr/0002` through `0008`, all `Status: Proposed` alongside `0001`):
  - `ADR-0002` (strict-script scope & conformance), `ADR-0003` (LLVM backend & ELF linking), `ADR-0004` (value representation & ABI), `ADR-0005` (explicit completion propagation), `ADR-0006` (precise GC rooting & environments), `ADR-0007` (native async continuation design), `ADR-0008` (coverage & CI strategy).
- Minimal Week 1 LLVM-to-object-to-ELF native execution PoC (`crates/codegen/tests/native_elf_poc.rs`):
  - Compiles `njc_poc_compute(40, 2)` + `main` via Inkwell `0.11.0` / LLVM `23.1.5` in both Debug (`OptimizationLevel::None`) and Release (`OptimizationLevel::Default` + `default<O2>`), emits ELF64 relocatable `.o`, links with `clang` to PIE ELF64 x86-64 binaries, verifies `readelf -h`, `nm` (`T njc_poc_compute`, `T main`), and `ldd` (zero LLVM or JS-engine references), and executes under `Command::env_clear()` outputting `42\n` with exit status `0` (`2 passed`).

## Blockers

- None locally or in CI. Stopping at the Week 1 checkpoint (`GOAL.md` §22) pending maintainer review and acceptance of `ADR-0001` through `ADR-0008` before starting Week 2 implementation.

## Deferred / open decisions

- Project license (`GOAL.md` §13).
- Maintainer acceptance of `ADR-0001` through `ADR-0008`.
- Branch-coverage strategy (`ADR-0008`): dedicated pinned-nightly `--branch` CI job vs. documented stable-only waiver; CI coverage gate activation timing; action SHA pinning and minimal LLVM 23 apt install.
- Language & conformance pins (`ADR-0002`): ECMA-262 2026 (17th ed.) vs. 2025, mandatory `"use strict";` directive with no opt-in CLI flag, Node.js `v26.13.1` `vm.runInNewContext` differential runner, and exact `tc39/test262` commit SHA.
- Runtime ABI details (`ADR-0004`–`0007`): NaN canonicalization vs. raw IEEE-754 bit preservation, runtime panic boundary (`panic = "abort"` vs. `catch_unwind` returning `COMPLETION_FATAL_INTERNAL`), and unhandled Promise rejection exit code (`1`).

## Next authorized tasks

**Checkpoint:** Wait for maintainer review and authorization before starting Week 2 (`GOAL.md` §22). Once authorized:

1. Accept/revise `ADR-0001` through `ADR-0008` and apply approved CI/coverage updates (`.github/workflows/ci.yml`, `scripts/coverage.sh`).
2. Week 2 vertical slice (`GOAL.md` §17.3, §20): parser adapter (`SourceType::script()`, `"use strict";`), diagnostics, minimal IR + verifier, `runtime-abi` SysV layout spike, and CLI `njc build`/`run`/`check` compiling and running a native JS arithmetic + print program.
