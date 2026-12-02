# Progress

## Current state

- **Date:** 2026-12-01
- **Week:** 2 (Day 12 production compiler pipeline and public CLI complete).
- **Active milestone:** Weeks 1–2 — toolchain spike, workspace, parser, ABI prototype, CLI, CI.
- **Week 1 gate:** Accepted and ready for Week 2. Day 7 passed the clean
  checkout and both exact-SHA GitHub Actions workflows.
  [Day 7 verification](reviews/week-01-acceptance.md#day-7-publication-and-acceptance--2026-12-01)
- **Weeks 1–2 gate:** Requires a native JavaScript arithmetic and print slice
  after explicit Week 2 authorization.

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
  - Research addendum (`docs/research/week-01/day3-llvm-abi-and-errors.md`): verified SysV AMD64 integer/pointer ABI, deterministic ELF64 `.o` byte emission on LLVM `23.1.5`, `OptimizationLevel::None` vs `default<O2>` effects, error taxonomy & stale-output hazard, and `file`/`readelf`/`nm`/`ldd` patterns.
  - `crates/codegen` production modules (`src/{lib,error,target,emit,linker}.rs`) + Day 3 spike suite (`crates/codegen/tests/native_compilation_spike.rs`, 9 integration tests, 6 unit tests): 100.00% coverage across all `njc-codegen` production files, zero `unsafe`, zero warnings.
- Day 4 native verification harness, fixtures, Node.js oracle adapter, strict 100.00% raw coverage gate, and CI hardening:
  - Day 4 research notes:
    - `docs/research/week-01/day4-verification-architecture.md` (5-layer native compiler verification pyramid, process-group timeout cleanup, fixture conventions, `vm.runInNewContext` Node oracle normalization, Test262 acquisition & 5-bucket reporting, deferred property/fuzz/mutation/sanitizer roadmap).
    - `docs/research/week-01/day4-coverage-and-ci.md` (stable `1.100.1` branch-coverage feasibility, ready-to-enable pinned-nightly CI job blueprint, raw-count gate design, SHA-pinned CI action inventory).
  - `crates/test-harness` (`njc-test-harness`, zero new external crates, zero `unsafe`, zero shell interpolation):
    - `src/error.rs` (`HarnessError`, 10 structured variants with `Display` and `Error::source`)
    - `src/workspace.rs` (`TestWorkspace` with process/atomic-unique temp dirs, auto-cleanup on drop, and opt-in `preserve_on_drop`)
    - `src/runner.rs` (`EnvMode`, `ExecConfig`, `Termination`, `ExecOutcome`, `run_executable` with `process_group(0)`, concurrent stdout/stderr draining, and full process-group `SIGKILL` timeout cleanup verified against live descendant processes)
    - `src/artifacts.rs` (`ArtifactReport`, `inspect_object_file`, `inspect_native_executable` verifying `ELF64`/`X86-64`/`REL`/`DYN`/`EXEC`, global `T` symbols, and zero `llvm`/`node`/`v8`/`javascriptcore`/`quickjs`/`spidermonkey`/`mozjs` linkage)
    - `src/fixture.rs` (`FixtureSpec`, `ExpectedOutcome`, `FixtureError`, `parse_fixture_str`, `parse_fixture_file`, `verify_outcome`)
    - `src/oracle.rs` (`NodeOracle`, `NodeVersion`, `OracleResult`, `parse_node_version` — testing-only Node.js adapter with version pinning and `vm.runInNewContext` `Script`-goal isolation + `NO_COLOR=1`)
  - Test directory documentation & fixtures:
    - `tests/{fixtures,integration,differential,conformance,stress}/README.md` (honest Active vs. Deferred status, zero placeholder differential/conformance/stress tests).
    - `tests/fixtures/day3_{exit_42,arithmetic,branching}.njc-fixture` exercised by `crates/test-harness/tests/native_spike_harness.rs` (6 integration tests covering Debug + Release, helper calls, concurrent isolated compilation/execution, and failure-artifact preservation).
  - Coverage gate & CI hardening:
    - `scripts/coverage.sh`: single-pass `--workspace --all-targets --locked` producing `target/llvm-cov/summary.json` and `lcov.info`, enforcing exact raw integer `missed == 0` for lines/functions/regions across all expected first-party `crates/*/src/**/*.rs` files (detecting uninstrumented production files), supporting `--unit` (report-only) and `--check-json <PATH>`, and explicitly reporting `branches: unavailable (requires nightly toolchain)` on stable Rust.
    - `scripts/test-coverage-gate.sh`: **7/7 PASS** (passes 100% + excluded test/dep files; rejects `99.99%` / `9999/10000` even with `percent: 100.0`, missed function, missed region, missing `crates/cli/src/main.rs`, and nightly 1-missed branch; passes nightly 0-missed branches).
    - `.github/workflows/ci.yml`: SHA-pinned all third-party actions (`actions/checkout@v5.1.0`, `Swatinem/rust-cache@v2.9.3`, `taiki-e/install-action@v2.90.11`, `actions/upload-artifact@v4.6.2`), minimal `permissions: { contents: read }`, minimal LLVM 23 apt packages, release build check, and dedicated `coverage` job running gate self-test, unit report, combined strict gate, and artifact upload.
  - Independent review finding resolved before commit: caught and fixed a Linux multi-threaded `ETXTBSY` race in `oracle::tests::verify_version_reports_spawn_failure_tool_failure_and_invalid_output` by extracting `NodeOracle::check_version_outcome` and removing temp-written shell scripts from unit tests.
  - Workspace verification gates:
    - `cargo fmt --all --check`: **PASS**
    - `cargo clippy --workspace --all-targets --locked -- -D warnings`: **PASS** (0 warnings)
    - `cargo build --workspace --release --locked`: **PASS**
    - `cargo test --workspace --locked`: **65/65 passed** (41 unit: 6 `njc-codegen` + 35 `njc-test-harness`; 24 integration: 3 `njc-cli` + 13 `njc-codegen` + 2 `njc-frontend` + 6 `njc-test-harness`; 0 failed, 0 ignored)
    - `./scripts/test-coverage-gate.sh`: **PASS (7/7)**
    - `./scripts/coverage.sh --unit`: **PASS** (`target/llvm-cov/unit-summary.json`)
    - `./scripts/coverage.sh`: **PASS** — exact raw integer coverage across all **11/11** expected first-party production files:
      - `cli` (`main.rs`): **3/3** lines, **1/1** functions, **3/3** regions (`miss=0`)
      - `codegen` (`emit.rs`, `error.rs`, `linker.rs`, `target.rs`): **259/259** lines, **35/35** functions, **262/262** regions (`miss=0`)
      - `test-harness` (`artifacts.rs`, `error.rs`, `fixture.rs`, `oracle.rs`, `runner.rs`, `workspace.rs`): **1405/1405** lines, **112/112** functions, **1501/1501** regions (`miss=0`)
      - **WORKSPACE TOTAL:** **1667/1667 lines**, **148/148 functions**, **1766/1766 regions** (`miss=0`, **100.00%** raw); `branches: unavailable (requires nightly toolchain)`.

- Day 5 independent Week 1 acceptance review & corrective fixes (`docs/reviews/week-01-acceptance.md`, verdict **`CONDITIONALLY READY`**):
  - Verified green GitHub Actions CI on Day 4 `origin/dev` (`b8698c8`): Run `46529689244` (`2026-11-30T22:42:11Z`, `2m28s`) — `fmt` (`13s`), `clippy + build + test` (`1m31s`), `coverage (100% raw-count gate)` (`2m23s`, uploaded `coverage-reports` `10,898` bytes).
  - Clean-checkout detached worktree reproduction passed all 7 build/lint/test/coverage gates from cold `target/` on `b8698c8`.
  - Resolved all 2 `HIGH` and 5 in-scope `MEDIUM` review findings:
    - `scripts/coverage.sh` + `scripts/test-coverage-gate.sh`: added `cargo llvm-cov clean --workspace --locked` before `--no-report` in both `--unit` and combined modes (preventing stale `.profraw` contamination) and Rust char/byte-char literal stripping preserving lifetimes (`9/9` gate self-tests pass).
    - `crates/test-harness/src/artifacts.rs`, `crates/codegen/tests/{native_elf_poc,native_compilation_spike}.rs`, `ADR-0003`: replaced `ldd` with static `readelf -d` (`DT_NEEDED` SONAME inspection) to eliminate the dynamic-loader trust-boundary hazard.
    - `crates/codegen/src/linker.rs`: cleared stale `output_path` files on pre-link errors (`EmptyObjectList`, `LinkerSpawn`) as well as `LinkerFailed`.
    - `crates/test-harness/src/runner.rs`: added `kill_process_group_by_id` on early direct-child exit before joining pipe reader threads (+ regression test), documented `setsid()`/`setpgid()` limitation, and widened timeout test margin.
    - `ADR-0006` & `ADR-0008` (all ADRs kept `Status: Proposed`): added dual caller+callee `env` GC rooting contract and `njc_rt_push_root_frame(ctx, frame_ptr, count: u32)` to `ADR-0006`; synced `ADR-0008` with Day 4/5 coverage script and CI run `46529689244`.
  - Post-fix Day 5 workspace verification gates:
    - `cargo fmt --all --check`: **PASS**
    - `cargo clippy --workspace --all-targets --locked -- -D warnings`: **PASS** (0 warnings)
    - `cargo test --workspace --locked`: **66/66 passed** (42 unit: 6 `njc-codegen` + 36 `njc-test-harness`; 24 integration: 3 `njc-cli` + 13 `njc-codegen` + 2 `njc-frontend` + 6 `njc-test-harness`; 0 failed, 0 ignored)
    - `./scripts/test-coverage-gate.sh`: **PASS (9/9)**
    - `./scripts/coverage.sh --unit` (clean, immediately after combined): **PASS** — **1671/1745** lines (`miss=74`), **146/154** functions (`miss=8`), **1761/1839** regions (`miss=78`), zero stale profile contamination
    - `./scripts/coverage.sh`: **PASS** — exact raw integer coverage across all **11/11** expected first-party production files:
      - `cli` (`main.rs`): **3/3** lines, **1/1** functions, **3/3** regions (`miss=0`)
      - `codegen` (`emit.rs`, `error.rs`, `linker.rs`, `target.rs`): **264/264** lines, **35/35** functions, **264/264** regions (`miss=0`)
      - `test-harness` (`artifacts.rs`, `error.rs`, `fixture.rs`, `oracle.rs`, `runner.rs`, `workspace.rs`): **1478/1478** lines, **118/118** functions, **1572/1572** regions (`miss=0`)
      - **WORKSPACE TOTAL:** **1745/1745 lines**, **154/154 functions**, **1839/1839 regions** (`miss=0`, **100.00%** raw); `branches: unavailable (requires nightly toolchain)`.

## Day 6 closeout

- Resolved OM1, OM3, OL1, OL4, and OL5. Documented the accepted or provisional
  status of each ADR in the [ADR index](adr/README.md).
- Adopted Apache-2.0 and reviewed all locked dependency licenses.
- Passed 81 workspace tests, 17 release-profile native ELF integration tests,
  14 coverage-gate self-tests, formatting, Clippy, and locked debug and release
  builds. Stable and nightly combined coverage both measured 985/985 lines,
  108/108 functions, and 908/908 regions. Nightly measured 100/100 branches.
- See the [Day 6 research note](research/week-01/day6-coverage-and-ci.md) for
  raw per-crate and unit-only results and reproducibility evidence.

## Day 7 stabilization

- Reproduced the accepted Day 6 baseline independently and matched the
  same-SHA GitHub Actions coverage artifacts for all 11 executable files.
- Fixed ELF inspection under translated tool output. The corrected clean
  checkout passed 82 workspace tests, 17 release-profile native tests,
  and 14 coverage-gate self-tests. Both coverage modes reproduced from
  clean profiles. Combined coverage reached 986/986 lines, 108/108
  functions, 910/910 regions, and 100/100 nightly branches.
- Reviewed the accepted contracts and provisional designs. The first Week 2
  batch should prove the SysV ABI and Rust archive linkage, including
  coverage profile collection from the emitted ELF subprocess.

## Day 8 runtime ABI and static linking

- The version 1 C ABI, 16-byte value layout, completion codes, static
  runtime archive and panic boundary are implemented.
- Generated LLVM objects call Rust and run after removing the archive and
  build workspace. The tests verify a GNU/glibc PIE, exact tagged-value
  payloads, startup version rejection, and fatal status 3 after a caught
  panic. Both pinned toolchains collect coverage through the native ELF.
- The clean worktree passed 93 workspace tests, 19 release-profile native
  tests, and 20 gate self-tests. Combined coverage was 1125/1125 lines,
  132/132 functions, 1046/1046 regions, and 116/116 nightly branches.
  [Day 8 verification](research/week-02/day8-runtime-abi-and-linking.md)

## Day 9 production JavaScript frontend

- Implemented `njc-diagnostics` (`SourceId`, `Span`, `LineColumn`, `SourceFile`,
  `SourceMap`, `Diagnostic`, `DiagnosticCategory`, `DiagnosticCode`,
  `sort_diagnostics`, and panic-free deterministic diagnostic rendering).
- Implemented `njc-frontend` wrapping pinned Oxc `0.160.0` (`SourceType::script()`),
  `ADR 0002` `"use strict";` directive prologue enforcement, strict-mode
  early-error checks (`with`, `delete` on identifier, legacy octal/non-octal
  numeric and string literals, `eval`/`arguments` binding/assignment, strict
  reserved words, duplicate formal parameters), and Week 2 syntax subset
  classification (`"use strict"; console.log(20 + 22);`).
- Added differential parsing tests against pinned Node.js `v26.13.1`
  (`vm.Script`) and recorded Week 2 research in
  [Day 9 frontend research](research/week-02/day9-frontend-and-oxc.md).

## Day 10 semantic analysis, IR, and lowering

- Implemented `njc-semantics` (`SemanticProgram`, `SemanticStmt`, `SemanticExpr`,
  `SemanticType::{Number, Undefined}`, `HostBinding::ConsoleLog`, and `analyze`),
  validating Week 2 numeric/arithmetic expressions and resolving `console.log(...)`
  while rejecting general identifiers, member accesses, and non-Number operands
  with `NJC-0300` (`UnsupportedSyntax`).
- Implemented `njc-ir` (`ValueId`, `BlockId`, `ValueCategory::{Number, Dynamic}`,
  `BinaryArithOp`, `HostOp::ConsoleLog`, `Instruction`, `Terminator::ReturnNormal`,
  `verify_program`, and deterministic `format_program`) with zero Oxc or LLVM
  dependencies.
- Implemented `njc-lowering` (`lower_program`) translating `SemanticProgram` into
  verified `IrProgram` in strict left-to-right evaluation order without constant
  folding, plus end-to-end `frontend -> semantics -> lowering -> verify_program`
  integration tests for `"use strict"; console.log(20 + 22);` and nested/special
  IEEE-754 expressions.
- Recorded Week 2 research in
  [Day 10 semantics and IR research](research/week-02/day10-semantics-and-ir.md).

## Day 11 LLVM lowering and native runtime operations

- Extended `njc-runtime-abi` with `RUNTIME_CONSOLE_LOG_SYMBOL` (`njc_rt_console_log`)
  and `RUNTIME_NUMBER_EXP_SYMBOL` (`njc_rt_number_exp`) and their C ABI signatures.
- Implemented `njc-runtime` operations (`format_ecmascript_number` per ECMA-262
  §6.1.6.1.20, `njc_rt_number_exp` per §6.1.6.1.3, and panic-contained fallible
  `njc_rt_console_log` / `write_console_log`).
- Implemented production NativeJS IR -> LLVM IR lowering (`lower_ir_to_module`)
  in `njc-codegen`, verifying IR first, preserving strict IEEE-754 semantics
  (zero fast-math flags, bit-exact `f64` constants), lowering `console.log`
  calls with completion-status propagation, and verifying emitted LLVM modules.
- Added end-to-end native JS execution & differential verification against
  pinned Node.js `v26.13.1` in `crates/test-harness/tests/native_js_execution.rs`
  (compiling `"use strict"; console.log(20 + 22);` and 7 numeric/formatting
  fixtures to standalone PIE ELF64 executables, running in `EnvMode::Clean`
  after deleting the runtime archive directory, matching Node byte-for-byte in
  both Debug and Release).
- Recorded Week 2 research in
  [Day 11 LLVM lowering and runtime research](research/week-02/day11-llvm-lowering-and-runtime.md).

## Day 12 production compiler pipeline and public CLI

- Implemented zero-dependency `njc.toml` configuration parsing, discovery, and
  path resolution in `crates/cli/src/config.rs` (`[project]` + `[build]`).
- Implemented the production compiler orchestration driver in
  `crates/cli/src/driver.rs` connecting `SourceFile` -> `njc-frontend` ->
  `njc-semantics` -> `njc-lowering` -> `njc-ir::verify_program` ->
  `njc-codegen::lower_ir_to_module` -> `compile_module_to_object` ->
  runtime archive discovery -> `link_runtime_executable` -> failure-safe
  staging publication.
- Exposed `njc build` (`[INPUT]`, `-o`, `--release`, `--emit exe|ir|llvm-ir|obj`,
  `--config`, `--runtime-archive`, `--profiler-archive`) and `njc check` in
  `crates/cli/src/cli.rs` and `crates/cli/src/main.rs`.
- Verified live compilation and native execution of `js-comp-test/main.js`
  through both `njc build` (config-driven) and `njc build main.js --release -o out/main-rel`
  producing standalone PIE ELF64 executables outputting `42` with exit `0`.
- Recorded Week 2 research in
  [Day 12 driver and CLI research](research/week-02/day12-compiler-driver-and-cli.md)
  and updated `README.md` and `js-comp-test/README.md`.

## Deferred work

- Maintainer confirmation of the empirically verified ABI and GNU linker
  details, plus runtime installation and packaged discovery for the future CLI.
- Provisional GC, closure, async, and Test262 plans at their scheduled milestones.
- Enable the nightly job on PRs and pushes after Week 2 authorization.
- Revisit the trusted-fixture oracle design before using it for untrusted
  fuzzing. The higher-level CLI will own stale output removal before linking.

## Next authorized tasks

Day 12 is complete. Wait for explicit maintainer authorization to begin Day 13.
