# Progress

## Current state

- **Date:** 2026-11-30
- **Week:** 1 (Day 3 complete; stopping at Day 3 checkpoint — do not advance to Day 4 or Week 2 without authorization)
- **Active milestone:** Weeks 1–2 — toolchain spike, workspace, parser, ABI prototype, CLI, CI
- **Milestone gate:** not passed (Week 1 research, ADRs, CI verification, LLVM→ELF PoC, and Day 3 `njc-codegen` foundation + spike verification complete; Weeks 1–2 exit gate requires ADR acceptance, Day 4 generalized native verification harness, and the Week 2 JS parser → LLVM → ELF arithmetic+print program)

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
- Day 3 `njc-codegen` backend, linker foundation, research addendum, and native compilation spike verification:
  - Research addendum (`docs/research/week-01/day3-llvm-abi-and-errors.md`): verified SysV AMD64 integer/pointer ABI (`%rdi`–`%r9`, `0x8(%rsp)`, `%rax`/`%eax`, callee-saved registers, 16-byte call alignment), deterministic ELF64 `.o` byte emission on LLVM `23.1.5` (`-O0` and `-O2`), `OptimizationLevel::None` vs `default<O2>` effects, error-handling taxonomy & stale-output hazard, and exact `file-5.48` / `GNU Binutils 2.47` / `glibc 2.44` verification patterns.
  - `crates/codegen` production modules (`src/{lib,error,target,emit,linker}.rs`): structured `CodegenError` (10 variants with `Display` and `Error::source`), `OptLevel`/`TargetConfig`/`init_x86_target_once`/`validate_linux_x86_64_triple`/`create_target_machine`/`configure_module` (PIC, baseline `"x86-64"`, zero fast-math), `verify_module`/`run_pass_pipeline` (`set_verify_each(true)`)/`optimize_module`/`emit_object_bytes` (`write_to_memory_buffer`)/`emit_object_file`/`compile_module_to_object`, and `LinkConfig`/`link_executable` (direct `Command` invocation of `clang`, validation, stderr capture, stale-output removal on link failure). Zero `unsafe` blocks, zero clippy/rustdoc warnings.
  - Day 3 native compilation spike & failure-path test suite (`crates/codegen/tests/native_compilation_spike.rs`, 9 integration tests): verified exit-42, integer arithmetic (`mul`/`sub`/`sdiv`/`srem`/`add` -> `30`), `noinline` helper call (`njc_spike_calc` -> `47`), conditional branching (`icmp sgt` + `br i1` + `phi`, `njc_spike_choose` -> `36`), reproducible `.o` byte emission across Debug and Release, and all `CodegenError` failure paths + stale-output removal.
  - ELF/artifact verification evidence: `file`, `readelf -h` (`ELF64`, `X86-64`, `REL`/`DYN`), `nm -n --defined-only` (`T main`, `T njc_spike_calc`, `T njc_spike_choose`), `objdump -d`, `ldd` (zero `llvm`/`node`/`v8`/`javascriptcore`/`quickjs`/`spidermonkey`/`mozjs`), and `Command::env_clear()` execution all pass across Debug and Release.
  - Workspace verification gates: `cargo fmt --all --check` pass, `cargo clippy --workspace --all-targets --locked -- -D warnings` pass, `cargo test --workspace --locked` **24/24 passed**, `cargo build --workspace --release --locked` pass.
  - Exact coverage (`scripts/coverage.sh` via `cargo-llvm-cov 0.9.2`): **100.00%** across all workspace production files — `cli/src/main.rs` (3/3R, 1/1F, 3/3L), `codegen/src/emit.rs` (79/79R, 16/16F, 92/92L), `codegen/src/error.rs` (45/45R, 2/2F, 30/30L), `codegen/src/linker.rs` (87/87R, 8/8F, 77/77L), `codegen/src/target.rs` (51/51R, 9/9F, 60/60L); **TOTAL 265/265 regions (100.00%), 36/36 functions (100.00%), 262/262 lines (100.00%)**.

## Blockers

- None locally or in CI. Stopping at the Day 3 checkpoint pending maintainer review and authorization before starting Day 4 or Week 2.

## Known limitations & deferred / open decisions

- Branch coverage (`--branch`) is unavailable on stable Rust `1.100.1` (`ADR-0008`; requires pinned nightly or documented stable-only waiver).
- `ADR-0001` through `ADR-0008` remain `Status: Proposed` pending maintainer acceptance.
- Pre-link stale-output removal (when IR verification, emission, or `LinkerSpawn` fails before `ld` executes) will need to be enforced by the higher-level CLI build orchestrator when `njc build` is implemented in Week 2.
- Project license (`GOAL.md` §13).
- Language & conformance pins (`ADR-0002`): ECMA-262 2026 (17th ed.) vs. 2025, mandatory `"use strict";` directive with no opt-in CLI flag, Node.js `v26.13.1` `vm.runInNewContext` differential runner, and exact `tc39/test262` commit SHA.
- Runtime ABI details (`ADR-0004`–`0007`): NaN canonicalization vs. raw IEEE-754 bit preservation, runtime panic boundary (`panic = "abort"` vs. `catch_unwind` returning `COMPLETION_FATAL_INTERNAL`), and unhandled Promise rejection exit code (`1`).

## Next authorized tasks

**Checkpoint:** Stop at Day 3. Wait for maintainer review and authorization before advancing to Day 4 or Week 2 (`GOAL.md` §22). Recommended next steps once authorized:

1. **Day 4 (Week 1):** Build generalized native execution verification infrastructure in `crates/test-harness` (reusable ELF/symbol/dependency inspection, isolated subprocess runner with timeouts, Debug/Release differential helper) and finalize `ADR-0001`–`0008` review + CI/coverage updates (`.github/workflows/ci.yml`, `scripts/coverage.sh`).
2. **Week 2 vertical slice (`GOAL.md` §17.3, §20):** Parser adapter (`SourceType::script()`, `"use strict";`), diagnostics, minimal IR + verifier, `runtime-abi` SysV layout spike, and CLI `njc build`/`run`/`check` compiling and running a native JS arithmetic + print program.
