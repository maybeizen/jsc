# Week 1 Independent Acceptance Review — NativeJS (`njc`)

- **Date:** 2026-11-30
- **Branch / Baseline:** `dev` (baseline audited at `b8698c8` / `origin/dev`, with Day 5 corrective commits applied locally on `dev`, unpushed)
- **Active Milestone:** Weeks 1–2 — Toolchain spike, workspace, parser, ABI prototype, CLI, CI (`GOAL.md` §12, §20)
- **Final Acceptance Recommendation:** **`CONDITIONALLY READY`**

---

## 1. Executive Summary

An independent, multi-role Day 5 acceptance review was conducted across all Week 1 deliverables of NativeJS (`njc`): architecture & ADRs (`ADR-0001`–`0008`), native LLVM/ELF backend (`njc-codegen`), verification infrastructure (`njc-test-harness` and `tests/`), clean-checkout reproducibility & git hygiene, and coverage & GitHub Actions CI.

Phase 1 (strictly read-only) uncovered **0 `BLOCKER`**, **2 `HIGH`**, and **9 `MEDIUM`** findings (plus `LOW` and `INFORMATIONAL` observations). All **2 `HIGH`** findings and **5 in-scope `MEDIUM`** findings were fixed and independently re-verified during Day 5:

- **`HIGH` (Resolved):** `scripts/coverage.sh` stale `.profraw` contamination on repeated runs (now cleans via `cargo llvm-cov clean --workspace --locked` before `--no-report` in both `--unit` and combined modes).
- **`HIGH` (Resolved):** `ADR-0006` omitted the GC rooting contract for `env` / callee `JsFunction` across `JsFnEntry` calls (explicit dual caller+callee rooting contract and `njc_rt_push_root_frame(ctx, frame_ptr, count: u32)` signature added to `ADR-0006`).
- **`MEDIUM` (Resolved):** `ldd` trust-boundary violation in ELF dependency inspection replaced with static `readelf -d` (`DT_NEEDED` SONAME parsing) across `njc-test-harness`, `njc-codegen` tests, and `ADR-0003`.
- **`MEDIUM` (Resolved):** `link_executable` now removes stale `output_path` binaries on pre-link failures (`EmptyObjectList`, `LinkerSpawn`) as well as `LinkerFailed`.
- **`MEDIUM` (Resolved):** `runner.rs` now terminates the child process group (`kill_process_group_by_id`) on early direct-child exit before joining pipe reader threads, preventing background same-PGID descendants from bypassing `config.timeout`.
- **`MEDIUM` (Resolved):** `scripts/coverage.sh` Rust source scanner now strips char/byte-char literals (`'"'`, `'{'`, `'}'`, `b'"'`) while preserving lifetimes (`'a`), verified by 2 new self-test cases (9/9 passing).
- **`MEDIUM` (Resolved):** `ADR-0008` synchronized with Day 4's embedded Python 3 raw-count validator, SHA-pinned `taiki-e/install-action`, and verified CI run `46529689244`.

With **0 unresolved `BLOCKER` or `HIGH` findings**, **66/66** passing workspace tests, **9/9** passing coverage-gate self-tests, **100.00% raw integer coverage** (`1745/1745` lines, `154/154` functions, `1839/1839` regions, `0` missed across `11/11` production files), and verified green GitHub Actions CI on `b8698c8` (run `46529689244`), the Week 1 foundation is **`CONDITIONALLY READY`** pending maintainer sign-off on open decisions (ADRs `0001`–`0008`, license, branch coverage Option A vs B) and remote CI verification after authorization to push Day 5 commits to `origin/dev`.

---

## 2. Scope of Review

The review independently audited five domains against `GOAL.md` (§1–§22):

1. **Architecture & ADRs (`arch-reviewer`):** `GOAL.md`, `docs/progress.md`, `docs/runtime-abi.md`, `docs/compatibility.md`, `docs/testing.md`, `docs/adr/README.md`, `docs/adr/0001`–`0008`, and `docs/research/week-01/*.md`.
2. **Native Backend & ELF Artifacts (`backend-reviewer`):** `crates/codegen/` (`Cargo.toml`, `src/{lib,error,target,emit,linker}.rs`, `tests/{toolchain_compat,native_elf_poc,native_compilation_spike}.rs`), `crates/test-harness/src/artifacts.rs`, `ADR-0003`, and Day 1/3 LLVM research notes.
3. **Verification Infrastructure & Oracle (`verification-reviewer`):** `crates/test-harness/` (`Cargo.toml`, `src/{lib,error,workspace,runner,artifacts,fixture,oracle}.rs`, `tests/native_spike_harness.rs`), `tests/**`, and Day 4 verification research notes.
4. **Clean-Checkout Reproducibility & Repo Hygiene (`repro-reviewer`):** Fresh detached git worktree build/test/coverage from `HEAD`, dependency audit (`Cargo.toml` / `Cargo.lock`), Conventional Commits history, `.agent-changes/` completeness, and zero premature Week 2 implementation.
5. **Coverage Gate & CI Pipeline (`coverage-ci-reviewer`):** `scripts/coverage.sh`, `scripts/test-coverage-gate.sh`, `.github/workflows/ci.yml`, `rust-toolchain.toml`, branch coverage feasibility, and live GitHub Actions run inspection.

---

## 3. Architecture Review Results & ADR Approval Status Table

All eight foundational ADRs remain **`Status: Proposed`** (none marked Accepted by agents). They are partitioned into decisions that **must be finalized before Week 2** vs. decisions that should **remain provisional** until Week 2+ / Week 16+ implementation evidence exists.

| ADR | Decision Summary | Supporting Evidence | Key Risks / Open Points | Recommendation | Approval Status |
|---|---|---|---|---|---|
| **ADR-0001** | Rust `1.100.1` (ed. 2024/res 3), Oxc `=0.160.0`, Inkwell `=0.11.0` (`llvm23-1-prefer-dynamic`), LLVM/`clang` 23.1.x, `clap 4.6`, `cargo-llvm-cov 0.9.2` | Verified in `Cargo.toml`, `rust-toolchain.toml`, `Cargo.lock`, `toolchain_compat.rs`, green CI runs | Host LLVM `23.1.5` vs. CI `23.1.6` minor patch skew (benign so far; monitor profile-runtime linkage in Week 2) | **Finalize now** (active baseline) | `Proposed` (Ready for Maintainer Sign-off) |
| **ADR-0002** | ECMA-262 2026 (17th ed.), `SourceType::script()` + mandatory `"use strict";`, Node `v26.13.1` `vm.runInNewContext` oracle, pinned Test262 5-bucket harness | Oxc `0.160.0` source verified (`cjs` allows top-level `return`/`new.target`; parser omits some strict early errors); `oracle.rs` implements VM wrapper | `toolchain_compat.rs` still uses `SourceType::cjs()` (tracked in Migration); `GOAL.md` §3 snippet lacks `"use strict";`; `.nvmrc` pending; Test262 `sta.js`/`assert.js` audit deferred | **Finalize core entry-point & oracle now**; keep Test262 SHA & harness shim **provisional** (Week 15) | `Proposed` (Needs maintainer sign-off on ES2026 vs ES2025 & strict-only policy) |
| **ADR-0003** | Linux x86-64 SysV, `RelocMode::PIC`, CPU `"x86-64"`, `None` vs `Default` + `default<O2>`, no fast-math, `clang` driver, static `readelf -d` checks, future `libnjc_runtime.a` | Implemented in `crates/codegen/src/{target,emit,linker}.rs` (100% raw coverage), verified by `native_elf_poc` & `native_compilation_spike`; updated to `readelf -d` in Day 5 | `LinkConfig` has no static/system lib fields yet; `libnjc_runtime.a` + `CARGO_LLVM_COV=1` profile-runtime linkage untested on Ubuntu 24.04 (`libclang-rt-23-dev` not in CI apt list) | **Finalize core codegen/PIE contract now**; keep static-runtime & coverage link flags **provisional** until Week 2 spike | `Proposed` (Ready for Maintainer Sign-off on core backend) |
| **ADR-0004** | `#[repr(C)] struct JsValue { tag: u64, payload: u64 }` (16B, align 8, zero padding), tags `0..=5` (`TAG_UNDEFINED = 0`), `RUNTIME_ABI_VERSION = 1`, `crates/runtime-abi` single source | SysV AMD64 §3.2.3 eightbyte analysis sound; avoids `{ u32, u32, u64 }` Rust-vs-Inkwell mismatch | Hard cap of ≤2 by-value `JsValue` params after `ctx` (SysV 6-GP-reg split hazard); NaN canonicalization open; `PartialEq`/`Eq` is raw bit-equality, not JS `===`; needs Week 2 FFI spike | **Finalize core layout now** (recommend raw IEEE-754 NaN bits), gated on Week 2 ABI spike test | `Proposed` (Needs NaN decision + Week 2 FFI spike) |
| **ADR-0005** | `CompletionStatus` (`u32`: `0` Normal, `1` Throw, `2` FatalUnsupported, `3` FatalInternal) + rooted `out: *mut JsValue`; exit codes `0..=3`; no unwind across FFI | Avoids 24B SysV `sret` and hidden `pending_exception` state; cleanly separates uncatchable fatals from JS `try/catch/finally` | `panic = "abort"` is workspace-profile-wide in Cargo (breaks `#[should_panic]` tests) and disables `catch_unwind`; Rust 2024 `extern "C"` already aborts safely on unwind | **Finalize status/exit contract now**; standardize panic boundary on `catch_unwind` at `extern "C"` entry points (exit `3`) | `Proposed` (Needs panic-boundary revision) |
| **ADR-0006** | Non-moving mark-and-sweep GC, 16B `HeapObjectHeader`, shadow-stack `RootFrameHeader` + `[JsValue; N]`, heap `EnvFrameHeader`, 6-GP-reg `JsFnEntry` | Shadow-stack escape via opaque external `noinline` push/pop is sound without cross-TU LTO; Day 5 added `env`/callee rooting contract and `count` param to `njc_rt_push_root_frame` | Needs empirical verification under LLVM `default<O2>` in Week 2 ABI spike & Week 9 GC stress | **Keep PROVISIONAL** for Week 2 `HeapObjectHeader`/`RootFrameHeader` prototype; finalize with Week 9 GC evidence | `Proposed` (Provisional — HIGH rooting gap resolved in Day 5) |
| **ADR-0007** | Two-part native async lowering (`JsFnEntry` wrapper + `AsyncResumeFn` switch), 72B+ `AsyncFrameHeader`, FIFO `job_queue`, unhandled rejection exit `1` | Struct offsets (`0..72`) padding-free and 8-byte aligned; complies with `GOAL.md` §2/§7.8 (no bytecode interpreter) | Single `pending_completion_*` triple cannot represent nested `try/finally` suspended across `await`; `njc_rt_async_await` should return `CompletionStatus` to propagate `COMPLETION_FATAL_*`; `GOAL.md` §12 sets Week 16 async gate | **Keep PROVISIONAL** until Weeks 16–20; represent nested `finally` pending completions in `spill_slots` | `Proposed` (Provisional — defer acceptance to Week 16/20) |
| **ADR-0008** | 100% raw-count coverage gate on `crates/*/src/**`, unit + combined reports, SHA-pinned CI actions, minimal `apt.llvm.org` install, optional pinned-nightly `coverage-branch` job | Synced with Day 4/5 implementation (`scripts/coverage.sh`, `test-coverage-gate.sh` 9/9, CI run `46529689244` green); stable `--branch` exit 101 proven | Maintainer decision open: Option A (pinned-nightly `coverage-branch` job at Week 2 start) vs. Option B (documented stable-only waiver) | **Finalize Option A vs. Option B now** before Week 2 PRs | `Proposed` (Synced in Day 5; needs Option A/B decision) |

---

## 4. Native Backend Verification

Independently reproduced and audited (`crates/codegen` + `crates/test-harness/src/artifacts.rs`):

- **Target & IR verification:** `init_x86_target_once()` (`std::sync::Once`), Linux x86-64 triple validation, baseline `"x86-64"` CPU with `""` features, `RelocMode::PIC`, `CodeModel::Default`, `module.set_triple` + `module.set_data_layout`, and mandatory `module.verify()` before and after `default<O2>` (`set_verify_each(true)`).
- **Strict IEEE-754 & safety:** Zero `unsafe` blocks in `crates/codegen/` and `crates/test-harness/src/artifacts.rs`; zero fast-math flags emitted; `write_to_memory_buffer` + `std::fs::write` avoids non-UTF-8 path panics; deterministic byte-for-byte `.o` emission verified in both Debug and Release.
- **Genuine native execution:** Verified ELF64 x86-64 `REL` object files and `DYN` (PIE) executables (`readelf -h`, `file`), compiled global text symbols (`T main`, `T njc_poc_compute`, `T njc_spike_calc`, `T njc_spike_choose` via `nm -n --defined-only`), x86-64 disassembly (`objdump -d`), and isolated `env_clear()` execution producing expected outputs/exit codes (`42\n`, exits `0`/`42`/`30`/`47`/`36`).
- **Day 5 trust-boundary upgrade (`readelf -d`):** Replaced dynamic `ldd` invocation (which runs the dynamic loader on untrusted artifacts) with static `readelf -d <exe>` parsing `(NEEDED) Shared library: [<soname>]` entries and rejecting any `llvm`, `node`, `v8`, `javascriptcore`, `quickjs`, `spidermonkey`, or `mozjs` SONAME. Verified generated binaries depend only on `libc.so.6`.
- **Day 5 stale-output hardening:** `link_executable` now removes any pre-existing file at `output_path` on `EmptyObjectList` and `LinkerSpawn` in addition to `LinkerFailed`, verified by pre-seeded stale-file tests.

---

## 5. Verification Infrastructure Audit

Independently audited (`crates/test-harness/` and `tests/`):

- **Workspace isolation (`workspace.rs`):** Atomic + PID unique temporary directories, RAII drop cleanup, opt-in `preserve_on_drop` for failure post-mortems, and concurrent 4-thread isolation verified.
- **Process runner & timeout safety (`runner.rs`):** Zero shell interpolation, concurrent stdout/stderr reader threads preventing pipe deadlocks, `process_group(0)` isolation, and full process-group `SIGKILL` on timeout.
  - **Day 5 fix (early-exit PGID cleanup):** Added `kill_process_group_by_id(child.id())` on early direct-child exit before joining pipe reader threads, closing the hang window when a same-PGID background descendant inherits stdout/stderr. Verified by new regression test `run_executable_kills_same_pgid_descendant_after_early_child_exit`.
  - **Documented limitation (`setsid()` / `setpgid()`):** Descendants that explicitly detach into a new session/process group while retaining stdout/stderr pipes cannot be killed via `-pgid`; explicitly documented in `runner.rs` and `day4-verification-architecture.md`.
- **ETXTBSY / multi-thread stress check:** `cargo test -p njc-test-harness --locked` passed **5/5 consecutive runs** in Phase 1 (41/41 per run) and **3/3 consecutive runs** post-fix (42/42 per run), with zero intermittent races or `ETXTBSY` failures.
- **Node.js differential oracle (`oracle.rs`):** Strictly a test-only dependency; verifies pinned `node --version` (`v26.13.1`) and runs scripts in `vm.runInNewContext` with `NO_COLOR=1` and primitive `String(v)` `console.log`, omitting `module`/`require`/`exports`/`process`/`Buffer` and rejecting top-level `return`. Note: `node:vm` provides `Script`-goal isolation, not a hostile-code security sandbox (outer-realm `console` prototype documented as a LOW finding for future fuzzing).
- **Test directory honesty:** `tests/{fixtures,integration,differential,conformance,stress}/README.md` accurately distinguish active Week 1 fixtures from deferred Week 3+/15+ layers; zero placeholder differential, conformance, or stress tests.

---

## 6. Clean-Checkout Reproduction Results

Baseline clean-checkout audit (`HEAD` = `b8698c8`, isolated detached git worktree with cold `target/`, removed afterward):

- **Toolchain verified:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `llvm-config 23.1.5`, `clang 23.1.5` (`x86_64-pc-linux-gnu`), `node v26.13.1`, `cargo-llvm-cov 0.9.2`.
- **Dependencies:** 5 direct workspace dependencies (`oxc_allocator`, `oxc_parser`, `oxc_span` at `=0.160.0`; `inkwell =0.11.0`; `clap 4.6`), 119 total locked packages (11 workspace + 108 transitive); zero unintended dependencies.
- **Git & governance hygiene:** 25 Conventional Commits on `dev`; 107 tracked files (zero build artifacts/secrets); 18/18 Day 1–4 `.agent-changes/` entries immutable (1 commit each) with all 5 required sections; 8 scaffold crates remain untouched placeholders (zero premature Week 2 implementation).
- **Post-fix clean-checkout re-verification:** Scheduled immediately after Day 5 commits via `repro-reviewer` in a fresh detached worktree.

---

## 7. Exact Verification Commands & Outcomes

### Baseline Clean-Checkout Run (`b8698c8`)

| Command | Exit | Duration | Result |
|---|---:|---:|---|
| `cargo fmt --all --check` | `0` | `114 ms` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | `0` | `16,826 ms` | PASS (0 warnings) |
| `cargo build --workspace --locked` | `0` | `4,743 ms` | PASS |
| `cargo build --workspace --release --locked` | `0` | `7,741 ms` | PASS |
| `cargo test --workspace --locked` | `0` | `14,779 ms` | PASS (65/65) |
| `./scripts/test-coverage-gate.sh` | `0` | `365 ms` | PASS (7/7) |
| `./scripts/coverage.sh` | `0` | `24,141 ms` | PASS (`1667/1667` lines, `148/148` fns, `1766/1766` regions) |

### Post-Fix Verification (Day 5 Local Working Tree)

| Command | Exit | Result |
|---|---:|---|
| `cargo fmt --all --check` | `0` | PASS |
| `cargo clippy -p njc-codegen --all-targets --locked -- -D warnings` | `0` | PASS (0 warnings) |
| `cargo clippy -p njc-test-harness --all-targets --locked -- -D warnings` | `0` | PASS (0 warnings) |
| `cargo test -p njc-codegen --locked` | `0` | PASS (19/19: 6 unit, 13 integration) |
| `cargo test -p njc-test-harness --locked` (3 consecutive runs) | `0` | PASS (3/3 runs × 42/42: 36 unit, 6 integration) |
| `./scripts/test-coverage-gate.sh` | `0` | PASS (**9/9** self-tests, including char literals & lifetimes) |
| `./scripts/coverage.sh` | `0` | PASS (**1745/1745** lines, **154/154** fns, **1839/1839** regions, `miss=0`) |
| `./scripts/coverage.sh --unit` (immediately after combined) | `0` | PASS (**1671/1745** lines, **146/154** fns, **1761/1839** regions; zero stale `.profraw` contamination) |

---

## 8. Unit and Integration Test Counts (Post-Fix)

Total workspace tests: **66 passed, 0 failed, 0 ignored** (up from 65 after adding `run_executable_kills_same_pgid_descendant_after_early_child_exit`):

| Crate | Unit Tests | Integration Tests | Total |
|---|---:|---:|---:|
| `njc-cli` | 0 | 3 (`tests/cli.rs`) | 3 |
| `njc-codegen` | 6 | 13 (`native_compilation_spike`: 9, `native_elf_poc`: 2, `toolchain_compat`: 2) | 19 |
| `njc-frontend` | 0 | 2 (`tests/toolchain_compat.rs`) | 2 |
| `njc-test-harness` | 36 | 6 (`tests/native_spike_harness.rs`) | 42 |
| 7 scaffold crates | 0 | 0 | 0 |
| **WORKSPACE** | **42** | **24** | **66** |

---

## 9. Raw Coverage Statistics (Post-Fix)

Reported as exact raw integer counts (`covered/total`, `miss`) across all **11/11** dynamically discovered first-party production files under `crates/*/src/**/*.rs` (never rounded percentages).

### Combined Coverage (`./scripts/coverage.sh` — Hard Release Gate)

| Crate | Lines (`cov/tot, miss`) | Functions (`cov/tot, miss`) | Regions (`cov/tot, miss`) |
|---|---:|---:|---:|
| `cli` | `3/3 (miss=0)` | `1/1 (miss=0)` | `3/3 (miss=0)` |
| `codegen` | `264/264 (miss=0)` | `35/35 (miss=0)` | `264/264 (miss=0)` |
| `test-harness` | `1478/1478 (miss=0)` | `118/118 (miss=0)` | `1572/1572 (miss=0)` |
| **WORKSPACE** | **`1745/1745 (miss=0)`** | **`154/154 (miss=0)`** | **`1839/1839 (miss=0)`** |

- **Branches:** `unavailable (requires nightly toolchain)`
- **Expected production files checked:** `11` (`11` instrumented, `0` missing)
- **Gate status:** **PASSED** (`0` missed lines, `0` missed functions, `0` missed regions)

### Unit-Test-Only Coverage (`./scripts/coverage.sh --unit` — Report-Only, Clean Run)

| Crate | Lines (`cov/tot, miss`) | Functions (`cov/tot, miss`) | Regions (`cov/tot, miss`) |
|---|---:|---:|---:|
| `cli` | `0/3 (miss=3)` | `0/1 (miss=1)` | `0/3 (miss=3)` |
| `codegen` | `193/264 (miss=71)` | `28/35 (miss=7)` | `189/264 (miss=75)` |
| `test-harness` | `1478/1478 (miss=0)` | `118/118 (miss=0)` | `1572/1572 (miss=0)` |
| **WORKSPACE** | **`1671/1745 (miss=74)`** | **`146/154 (miss=8)`** | **`1761/1839 (miss=78)`** |

- **Branches:** `unavailable (requires nightly toolchain)`
- **Unit-only gap notes:** `cli/src/main.rs` (`0/3`) is a justified subprocess-only entry point tested via `crates/cli/tests/cli.rs`; `test-harness` has `0` unit gaps; `codegen/src/{error,target}.rs` pure logic gaps are tracked as a `LOW` follow-up for Week 2.

---

## 10. Branch Coverage Findings & Recommendation

- **Verified fact:** Pinned stable `rustc 1.100.1` rejects `cargo llvm-cov --branch` (exit `101`: `-Z coverage-options=branch` requires nightly). No nightly toolchain is installed locally; `rust-toolchain.toml` remains strictly on stable `1.100.1` (`GOAL.md` §4).
- **Honest enforcement:** `./scripts/coverage.sh` explicitly prints `branches: unavailable (requires nightly toolchain)` when `branches.count == 0` (never reporting 100%) and automatically enforces `branches missed == 0` whenever `branches.count > 0` (verified by self-tests #8 and #9).
- **Recommendation:** Accept **Option B (documented temporary limitation)** for Week 1 closeout (compliant with `GOAL.md` §21.1), and enable **Option A (dedicated pinned-nightly `coverage-branch` CI job)** at the start of **Week 2** when branching parser, semantic, IR, and runtime logic lands, keeping primary builds/tests/gates on pinned stable `1.100.1`.

---

## 11. CI Verification Status

- **Remote GitHub Actions (`origin/dev` at `b8698c8`):** **VERIFIED GREEN** — Run [`46529689244`](https://github.com/maybeizen/jsc/actions/runs/46529689244) (`2026-11-30T22:42:11Z`, total `2m28s`) passed all 3 jobs:
  - `fmt`: `success` (`13s`)
  - `clippy + build + test`: `success` (`1m31s`)
  - `coverage (100% raw-count gate)`: `success` (`2m23s`), uploaded `coverage-reports` (`10,898` bytes: `summary.json`, `unit-summary.json`, `lcov.info`).
- **Hardening verified:** All 7 third-party `uses:` references pinned to 40-char commit SHAs, top-level `permissions: { contents: read }`, minimal `apt.llvm.org` noble-23 install (no `llvm.sh`), `--locked` across all Cargo invocations.
- **Day 5 local commits:** Committed locally on `dev` and **not yet pushed** to `origin/dev`; remote CI verification of the Day 5 commits awaits maintainer authorization to push.

---

## 12. Classified Audit Findings & Resolution Status

### Resolved in Day 5 (2 `HIGH`, 5 `MEDIUM`, 3 `LOW`)

| ID | Severity | Source | Summary | Resolution in Day 5 |
|---|---|---|---|---|
| **H1** | `HIGH` | `coverage-ci` (#70) | `scripts/coverage.sh` did not clean stale `.profraw` files before `--no-report`, contaminating `--unit` / repeated runs | **RESOLVED (#76):** Added `cargo llvm-cov clean --workspace --locked` before `--no-report` in both modes; verified clean `--unit` after combined |
| **H2** | `HIGH` | `arch` (#68) | `ADR-0006` omitted GC rooting contract for `env` / callee `JsFunction` across `JsFnEntry` calls | **RESOLVED (#74):** Added explicit dual caller+callee `env` rooting contract to `ADR-0006` §3 |
| **M1** | `MEDIUM` | `backend` (#67) | `ldd` trust-boundary violation in ELF dependency inspection (`artifacts.rs`, `njc-codegen` tests, `ADR-0003`) | **RESOLVED (#74, #75):** Replaced `ldd` with static `readelf -d` (`DT_NEEDED` SONAME parsing) across `artifacts.rs`, `njc-codegen` tests, and `ADR-0003` |
| **M2** | `MEDIUM` | `backend` (#67) | `link_executable` left stale `output_path` intact on `EmptyObjectList` / `LinkerSpawn` | **RESOLVED (#74):** Validated `output_path` first and removed stale output file on `EmptyObjectList` and `LinkerSpawn` + regression tests |
| **M3** | `MEDIUM` | `verification` (#69) | `runner.rs` hung past `config.timeout` when child exited early while a same-PGID descendant held stdout/stderr open | **RESOLVED (#75):** Added `kill_process_group_by_id(child.id())` on early child exit before joining pipe threads + regression test |
| **M4** | `MEDIUM` | `coverage-ci` (#70) | `scripts/coverage.sh` scanner omitted Rust char/byte-char literals (`'"'`, `'{'`, `'}'`, `b'"'`) | **RESOLVED (#76):** Added char/byte-char literal stripping preserving lifetimes (`'a`) + 2 self-tests (`9/9` pass) |
| **M5** | `MEDIUM` | `arch` (#68) | `ADR-0008` text drifted from Day 4 `scripts/coverage.sh` and `.github/workflows/ci.yml` | **RESOLVED (#76):** Synced `ADR-0008` Context, Decision, Migration, and Tests with Day 4/5 implementation and CI run `46529689244` |
| **L1** | `LOW` | `arch` (#68) | `ADR-0006` left `RootFrameHeader.count` init unspecified in `njc_rt_push_root_frame` | **RESOLVED (#74):** Specified `njc_rt_push_root_frame(ctx, frame_ptr, count: u32)` |
| **L2** | `LOW` | `repro` (#66), `coverage-ci` (#70) | Stale `README.md`, `docs/progress.md`, `docs/testing.md`, and `tests/conformance/README.md` | **RESOLVED (#75, Day 5 docs):** Updated `README.md`, `tests/conformance/README.md`, `docs/progress.md`, and `docs/testing.md` |
| **L3** | `LOW` | `verification` (#69), `coverage-ci` (#70) | Undocumented `setsid()`/`setpgid()` timeout limitation; tight `250ms` timeout test margin in `runner.rs` | **RESOLVED (#75):** Documented `setsid()`/`setpgid()` limitation and widened `runner.rs` timeout test budget to `450ms` |

### Remaining Open Findings (0 `BLOCKER`, 0 `HIGH`, 4 `MEDIUM`, 5 `LOW`, 3 `INFORMATIONAL`)

| ID | Severity | Area | Summary | Target Resolution |
|---|---|---|---|---|
| **OM1** | `MEDIUM` | `ADR-0005` | `panic = "abort"` vs. `catch_unwind` tension with workspace Cargo profiles (`#[should_panic]` tests) | Revise `ADR-0005` §4 to standardize on `catch_unwind` -> `COMPLETION_FATAL_INTERNAL` (exit `3`) before Week 2 acceptance |
| **OM2** | `MEDIUM` | `ADR-0007` | Single `pending_completion_*` triple on `AsyncFrameHeader` cannot represent nested `try/finally` across `await` | Keep `ADR-0007` provisional; spill per-`finally` completion state into `spill_slots` in Week 20 design |
| **OM3** | `MEDIUM` | `ADR-0002` / `frontend` | `crates/frontend/tests/toolchain_compat.rs` still uses `SourceType::cjs()`; `GOAL.md` §3 snippet lacks `"use strict";` | Switch `toolchain_compat.rs` to `SourceType::script()` upon `ADR-0002` acceptance; confirm acceptance fixture adds `"use strict";` |
| **OM4** | `MEDIUM` | `ADR-0003` / `ADR-0008` | Week 2 `libnjc_runtime.a` staticlib linking & `CARGO_LLVM_COV=1` profile-runtime linkage untested (`libclang-rt-23-dev` not in CI apt list) | Validate in Week 2 runtime-linking spike; add `libclang-rt-23-dev` or `profiler_builtins` linkage if needed |
| **OL1** | `LOW` | `codegen` | `create_target_machine` skips `validate_linux_x86_64_triple` and uses `.expect()` on `None`; `error.rs`/`target.rs` pure logic lacks `#[cfg(test)]` unit tests | Harden `create_target_machine` and add unit tests in Week 2 `njc-codegen` batch |
| **OL2** | `LOW` | `ADR-0007` | `njc_rt_async_await` step 4 unconditionally returns `COMPLETION_NORMAL` without propagating `COMPLETION_FATAL_*` | Return `CompletionStatus` from `njc_rt_async_await` when finalizing `ADR-0007` (Week 20) |
| **OL3** | `LOW` | `oracle.rs` | `vm.runInNewContext` exposes host-realm `console` prototype (fine for trusted fixtures; unsafe for untrusted fuzzing) | Construct `sandbox`/`console` with `Object.create(null)` or inside VM realm before grammar fuzzing |
| **OL4** | `LOW` | `ci.yml` / `oracle.rs` | `.github/workflows/ci.yml` omits `timeout-minutes` and `concurrency`; `oracle.rs` timeout test uses `200ms` | Add `timeout-minutes: 20` + `concurrency` and widen `oracle.rs` timeout test margin in Week 2 CI batch |
| **OL5** | `LOW` | `workspace.rs` | `TestWorkspace::new` does not sanitize path-separator chars in caller-supplied `label` | Sanitize `label` (or keep internal-only contract explicit) in next `test-harness` touch |
| **OI1** | `INFO` | `ADR-0004` | Hard cap of ≤2 by-value `JsValue` params after `ctx` (SysV 6-GP-reg split boundary); `PartialEq`/`Eq` is raw bit-equality, not JS `===` | Document in `crates/runtime-abi` rustdoc and verify in Week 2 FFI spike |
| **OI2** | `INFO` | `tests/` | Five redundant `.gitkeep` files remain in populated `tests/*/` directories | Optional housekeeping cleanup |
| **OI3** | `INFO` | `GOAL.md` §13 | Project license not yet selected | Maintainer decision before public distribution |

---

## 13. Corrective Changes Made During Day 5

Committed locally on `dev` in 5 logical Conventional Commits (unpushed):

1. `fix(coverage): clean stale profraw before runs and strip rust char literals` (`scripts/coverage.sh`, `scripts/test-coverage-gate.sh`)
2. `fix(codegen): clear stale output on pre-link errors and use static readelf -d` (`crates/codegen/src/linker.rs`, `crates/codegen/tests/native_elf_poc.rs`, `crates/codegen/tests/native_compilation_spike.rs`)
3. `fix(test-harness): use static readelf -d and kill PGID on early child exit` (`crates/test-harness/src/artifacts.rs`, `crates/test-harness/src/runner.rs`, `crates/test-harness/tests/native_spike_harness.rs`)
4. `docs(review): add Week 1 acceptance report and update ADRs, README, and progress` (`docs/reviews/week-01-acceptance.md`, `docs/adr/0003-*.md`, `docs/adr/0006-*.md`, `docs/adr/0008-*.md`, `docs/research/week-01/day4-verification-architecture.md`, `docs/progress.md`, `docs/testing.md`, `README.md`, `tests/conformance/README.md`)
5. `chore: add Day 5 Swarm agent change log entries` (4 new `.agent-changes/` entries from `backend-reviewer`, `verification-reviewer`, `coverage-ci-reviewer`, and `arch-reviewer`)

---

## 14. Remaining Risks and Limitations

- **No JS compiler pipeline yet (expected for Week 1):** 8 crates (`frontend`, `semantics`, `ir`, `lowering`, `optimize`, `runtime-abi`, `runtime`, `diagnostics`) remain placeholders; the Weeks 1–2 exit gate still requires Week 2's JS parser → LLVM → ELF arithmetic+print program.
- **Branch coverage unmeasured on stable `1.100.1`:** Compound boolean/short-circuit branches will remain unmeasured until Option A (`coverage-branch` pinned-nightly job) is approved and enabled.
- **Untested Rust `staticlib` (`libnjc_runtime.a`) + `clang-23` coverage linkage:** Must be proven in Week 2's first runtime-linking spike.
- **`setsid()` / `setpgid()` detached descendants:** Cannot be reaped via process-group `SIGKILL` in `runner.rs` (documented limitation; not exercised by `njc` native binaries).
- **Remote CI on Day 5 commits:** Verified locally; remote GitHub Actions execution awaits authorization to push `dev` to `origin/dev`.

---

## 15. Maintainer Decisions Required Before Week 2

1. **ADR acceptance (`ADR-0001`–`0008`):**
   - Accept `ADR-0001` (toolchain pins) and `ADR-0003` (core LLVM/ELF backend).
   - Accept `ADR-0002` after confirming ECMA-262 **2026 (17th ed.)** vs. 2025, mandatory `"use strict";` directive with no opt-in CLI flag (prepending `"use strict";` to the `GOAL.md` §3 acceptance fixture), and Node `v26.13.1` `vm.runInNewContext` oracle (deferring exact Test262 SHA to Week 15).
   - Accept `ADR-0004` core layout after confirming raw IEEE-754 NaN bit preservation (no canonicalization) and gating final sign-off on the Week 2 Inkwell↔Rust FFI spike.
   - Accept `ADR-0005` after confirming `catch_unwind` at `extern "C"` boundaries -> `COMPLETION_FATAL_INTERNAL` (exit `3`) instead of workspace-wide `panic = "abort"`.
   - Keep `ADR-0006` (GC/closures) and `ADR-0007` (async continuations) **provisional** until Week 2/9 and Week 16/20 evidence respectively.
   - Accept `ADR-0008` after selecting **Option A** (enable pinned-nightly `coverage-branch` CI job at Week 2 start) vs. **Option B** (documented stable-only waiver).
2. **Project license (`GOAL.md` §13):** Choose and record the repository license before public distribution.
3. **Push authorization:** Authorize pushing Day 5 commits on `dev` to `origin/dev` to verify green remote CI, and authorize opening Week 2.

---

## 16. Final Acceptance Recommendation

**Verdict: `CONDITIONALLY READY`**

- **Why Ready (Technical Gate):** Zero unresolved `BLOCKER` or `HIGH` findings; all Day 5 corrective fixes verified with 66/66 passing tests, 9/9 coverage-gate self-tests, exact 100.00% raw combined coverage (`1745/1745` lines, `154/154` functions, `1839/1839` regions), zero `unsafe` in backend/harness, static `readelf -d` ELF verification, clean-checkout reproducibility, and green remote CI on `b8698c8` (`46529689244`).
- **Why Conditional (Governance Gate):** Requires (1) maintainer sign-off on the open Week 1 decisions in §15 (`ADR-0001`–`0008`, branch coverage Option A/B, license), (2) push of Day 5 commits to `origin/dev` and green remote CI verification, and (3) explicit maintainer authorization to open Week 2 (`GOAL.md` §22).

## 17. Day 6 closeout — 2026-11-30

**Status: Week 1 accepted.** This section records Day 6 evidence while
preserving the Day 5 audit above. The corrected baseline passed clean-worktree
verification and both push and manual nightly GitHub Actions runs.

### Decisions and corrective work

| Finding | Day 6 disposition |
|---|---|
| OM1 | Accepted the Rust panic boundary in ADR 0005. Potentially panicking `extern "C"` runtime functions require unwind builds and `catch_unwind`. A caught panic propagates fatal status 3 without JS handlers or runtime cleanup. The generated-frame test belongs to the Week 2 ABI spike. |
| OM3 | Accepted ECMA-262 2026, explicit strict scripts, and the Node `v26.13.1` oracle. Oxc compatibility tests use the Script goal and verify strict-directive recognition and Script-only restrictions. The charter example begins with `"use strict";`. |
| OL1 | Validated explicit and struct-literal LLVM targets, including wrong OS and x32 rejection, and mapped lookup/construction errors to structured errors. Added isolated codegen tests. |
| OL4 | Added CI timeouts, cancellation scoped to the same PR, pinned Node setup, and a release-profile native test step. The Node oracle timeout test uses 500 ms with a 3-second execution bound. |
| OL5 | Sanitized workspace labels, bounded retries on stale directory name collisions, and tested lexical artifact path validation. |
| OI3 | Adopted Apache-2.0 with the official license text and metadata for all 11 workspace crates. Reviewed 108 third-party packages from the lockfile and recorded their licenses and redistribution obligations. |

[ADR statuses](../adr/README.md) record the approvals of the stable toolchain,
strict-script scope, Linux x86-64 LLVM/ELF backend, panic boundary, and nightly
coverage Option A. The 16-byte value representation and raw NaN bit
preservation are provisionally accepted pending the Week 2 ABI check.
The [license review](../research/week-01/day6-license-review.md) and
[architecture verification](../research/week-01/day6-adr-closeout.md) record
supporting evidence.

**Deferred:** OM4 and OI1 go to the Week 2 ABI and runtime-linking spike.
GC and closure milestones still require empirical evidence. OM2 and OL2
remain in the provisional async design. OL3 remains tied to untrusted
fuzzing work. OI2 is optional housekeeping. The exact Test262 revision and
harness remain provisional. The Day 5 audit had zero unresolved blockers
or high-severity findings. No Week 2 language features were introduced.

### Clean-worktree verification

The code and workflow baseline was
`0557d57a77d62cb3b828d7fd817e7a8b13f7531c`. The worktree was detached and
clean. `cargo fetch --locked` resolved dependencies without changes to the
lockfile.

| Command | Result |
|---|---|
| `cargo fetch --locked` | Passed |
| `cargo fmt --all --check` | Passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `cargo build --workspace --locked` | Passed |
| `cargo build --workspace --release --locked` | Passed |
| `cargo test --workspace --locked` | 81 passed (52 unit, 29 integration), zero failed or ignored |
| `cargo test --workspace --release --locked --test native_elf_poc --test native_compilation_spike --test native_spike_harness` | 17 native ELF tests passed, including debug and optimized generated code |
| `bash -n scripts/coverage.sh scripts/test-coverage-gate.sh` | Passed |
| `actionlint .github/workflows/ci.yml` | Passed with actionlint 1.7.12 |
| `./scripts/test-coverage-gate.sh` | 14 passed |
| `./scripts/coverage.sh --unit` | 973/985 lines, 107/108 functions, 897/908 regions |
| `./scripts/coverage.sh` | 985/985 lines, 108/108 functions, 908/908 regions |
| `./scripts/coverage.sh --branch` | Same line, function, and region counts, plus 100/100 branches |

Both combined gates passed on repeat from clean profiles, and the stable
unit report reproduced after a combined run. The
[coverage measurements](../research/week-01/day6-coverage-and-ci.md)
list per-crate counts, explain the production denominator change, and
justify the integration-only CLI and native-linker paths.

### Remote discovery and correction

The first [push run](https://github.com/maybeizen/jsc/actions/runs/46557138482)
and [manual run](https://github.com/maybeizen/jsc/actions/runs/46557136061) at
`2faa7cd2a27ac120507e53f266f1f68c7fdf6d8a` exposed an Ubuntu portability
failure. After an early child exit, a descendant kept the output pipe open
for 30 seconds. The runner now passes an explicit option terminator to the
external `kill` command before the negative process-group operand.
Regression tests bound both timeout and early-exit duration and check that
the descendant is gone or exited through Linux procfs. The local suites
and both strict coverage gates passed again after the correction.

At `0d8294b5e7a74e02bf27a140bec383250033e5fb`, the
[push run](https://github.com/maybeizen/jsc/actions/runs/46557697108) and
[manual run](https://github.com/maybeizen/jsc/actions/runs/46557696719)
passed formatting and the build/test job. The manual nightly job also passed
and uploaded [coverage-branch-reports](https://github.com/maybeizen/jsc/actions/runs/46557696719/artifacts/15443893631).
Both stable coverage jobs hit the 5-second `nm` deadline while inspecting
a test ELF. Artifact inspection now has a 20-second per-tool deadline.
Other subprocess deadlines are defined by their callers.

### Accepted CI baseline

GitHub Actions verified `ed822166856e76779a99b00ade75acd36c8a4224`
on `origin/dev` on 2026-11-30 (America/Indianapolis).

| Event | Workflow run | Jobs | Coverage artifacts |
|---|---|---|---|
| Push | [46558199088](https://github.com/maybeizen/jsc/actions/runs/46558199088) | Formatting, Clippy/build/test, stable coverage passed. The manual-only job was skipped. | [coverage-reports](https://github.com/maybeizen/jsc/actions/runs/46558199088/artifacts/15443604782) (8,494 bytes) |
| Manual dispatch | [46558197254](https://github.com/maybeizen/jsc/actions/runs/46558197254) | Formatting, Clippy/build/test, stable coverage, pinned-nightly branch coverage passed. | [coverage-reports](https://github.com/maybeizen/jsc/actions/runs/46558197254/artifacts/15443583646) (8,495 bytes) and [coverage-branch-reports](https://github.com/maybeizen/jsc/actions/runs/46558197254/artifacts/15444083777) (8,183 bytes) |

Downloaded the push stable and manual nightly reports. The unit, combined,
and branch summaries matched local raw counts for all 11 production files,
and both LCOV exports were present. The pushes fast-forwarded `origin/dev`
after a clean-tree, committed-file, and Gitleaks review.

Week 2 remains paused until explicit maintainer authorization. At that
point, activate automatic nightly branch verification per ADR 0008 and
address the deferred ABI and linking checks at their scheduled milestones.

## 18. Day 7 handover and stabilization — 2026-11-30

**Week 1 classification: ACCEPTED — READY FOR WEEK 2.**
The accepted Day 6 baseline was independently reproduced. The Day 7 locale
correction passed the full local gate and [remote verification](#day-7-publication-and-acceptance--2026-12-01).
Day 8 awaits explicit maintainer authorization.

### Handover and Day 6 verification

Reviewed the `GOAL.md` charter and both `.agents/rules/` records for Git
and the immutable changelog. No applicable `AGENTS.md` or additional
Antigravity rules were found. Cross-checked workspace and crate manifests,
the lockfile, version pins, README, progress, testing, compatibility and
ABI docs, ADRs 0001–0008, Week 1 research, the review and change records,
CI and coverage scripts, and affected source and tests. Independent
reviewers covered architecture and verification.

The executable Rust sources are the CLI scaffold, LLVM/ELF codegen, and
test harness. The harness depends on codegen. Oxc is exercised by frontend
compatibility tests. The frontend pipeline, semantic analysis, language IR,
lowering, and runtime remain future work. The CLI exposes help and version.
Native verification exercises emitted ELF code. The separate Node adapter
is for trusted, pinned-oracle fixtures.

Started with a clean `dev` at `76320c0d663b6649e17ae42df62f5599d133fea9`,
zero commits ahead or behind `origin/dev`. `git ls-remote --heads origin dev`
confirmed the same SHA at `https://github.com/maybeizen/jsc.git`. Reviewed
the incoming Day 6 Conventional Commits and immutable changelog entries.
The Day 6 acceptance commit changed documentation from the previously
green baseline. Independently reran its build, native test, and coverage
gates in a new detached worktree. Verified the exact-SHA GitHub Actions
jobs and downloaded their reports:

- [Push 46558539816](https://github.com/maybeizen/jsc/actions/runs/46558539816)
  passed formatting, Clippy/build/test, and stable coverage.
  [Stable artifact](https://github.com/maybeizen/jsc/actions/runs/46558539816/artifacts/15444203699)
- [Manual 46558538602](https://github.com/maybeizen/jsc/actions/runs/46558538602)
  passed those jobs and pinned-nightly branch coverage.
  [Nightly artifact](https://github.com/maybeizen/jsc/actions/runs/46558538602/artifacts/15443419290)

All 11 production-file records matched the local Day 6 rebuild in stable
unit, stable combined, and nightly combined metrics. Both LCOV reports
were present. Independently confirmed the Day 6 counts of 81 workspace
tests (52 unit, 29 integration), 17 release-profile native tests, and
14 gate self-tests. Day 6 stable and nightly combined counts agreed at
985/985 lines, 108/108 functions, and 908/908 regions. Nightly measured
100/100 branches. The stable unit report measured 973/985 lines, 107/108
functions, and 897/908 regions.

`cargo metadata --locked --format-version 1` confirmed 11 Apache-2.0
workspace packages and 108 external packages with recorded SPDX metadata.
The dependency license counts and `sha256sum LICENSE` matched the
[Day 6 license review](../research/week-01/day6-license-review.md).

### Architecture and findings

| ADR | Review disposition |
|---|---|
| 0001 | Accepted. Stable Rust, Oxc, Inkwell, and LLVM pins match manifests, lockfile, and tests. |
| 0002 | Strict Script goal, ECMA-262 2026, and the Node oracle accepted. Oxc tests confirm directive recognition and Script restrictions. The exact Test262 revision and harness remain provisional. |
| 0003 | Linux x86-64 ELF backend accepted. Static runtime archive, unwind libraries, and profile runtime linkage await the Week 2 spike. |
| 0004 | The tagged 16-byte value and raw NaN bits are provisionally accepted. Layout and register behavior across generated Rust calls remain to be measured. |
| 0005 | Completion statuses and the Rust panic boundary accepted. A generated-frame panic test must still verify direct host exit with status 3 and no runtime reentry. |
| 0006, 0007 | GC, closures, and async remain provisional. Both callers and callees root the environment under the proposed contract. Root publication under optimization and stable addresses for registered Rust frames need evidence. The pending async nesting and fatal-await issues remain deferred. |
| 0008 | Accepted. Stable production and nightly branch instrumentation use separate toolchains and coverage targets. Nightly CI remains manual. |

| Severity | Finding and disposition |
|---|---|
| Medium | GNU `readelf` can translate `Type:`. The harness rejected a valid relocatable under `LANGUAGE=ru LC_ALL=en_US.UTF-8`. Fixed in `a0ccc835be38b9613f23b9ea69bf58a2da640f35` by setting `LC_ALL=C` for inspection subprocesses. Added a child-environment regression test and reran the real ELF tests under the original locale. |
| Medium, Week 2 prerequisite | The native linking tests accept `ET_DYN` and `ET_EXEC`, while ADR 0003 describes PIE and a glibc interpreter. Host Clang decides the default and the object target validator also accepts musl. Make the supported linker, PIE, and interpreter contract explicit and assert it in the already deferred linking spike (OM4). Current host ELF tests pass. |
| Low | Clarified the compatibility matrix so it describes the planned strict compiler entry point and the exercised Oxc behavior. Aligned ADR 0006's outstanding verification note with the accepted fatal-internal cleanup exception described in ADR 0005 and ADR 0006 §2. |
| Low | Synthetic scanner probes found declaration-only trait methods and file-level `cfg(test)` can be counted as executable files, while raw function identifiers and nested generic bounds can be missed. Independently checked all 21 current Rust source files. The 11 executable files match the raw exports and the ten non-executable files contain stubs or reexports. Revisit discovery before relying on it for the affected source forms. A failed coverage rerun can retain older JSON/LCOV exports, so use artifacts only from successful runs. The command still fails and cleans instrumentation profiles. |

No high-severity or blocker findings were identified for the audited Week 1
scope. The linker failure regression still checks stale output removal.
Dependency inspection uses static `readelf -d`. Timeout and early-exit regressions verify same-group descendant
cleanup and closed output pipes. The documented detached-process limitation
remains. Workspace tests check cleanup, pathname validation, bounded retry,
and collision isolation. The historical `ETXTBSY` fix remains in place.
Oracle tests exercise existing binaries or inspect captured outcomes, and
the harness suite passed five consecutive runs, including concurrent native
compile/link/execute tests. The Node adapter retains its trusted-fixture
scope (OL3). GC, closure, async, and Test262 checks remain at their scheduled
milestones.

### Day 7 clean-checkout results

Verified `a0ccc835be38b9613f23b9ea69bf58a2da640f35` in a separate clean
detached worktree with a fresh `target/`. Linux x86-64 used Rust and Cargo
`1.100.1`, system LLVM and Clang `23.1.5`, GNU binutils `2.47`,
Node `v26.13.1`, and `cargo-llvm-cov 0.9.2`. The separate
`nightly-2026-11-25` pin resolved to Rust `1.102.0-nightly` with LLVM
`23.1.6`. Verified availability of `ld`, `readelf`, `nm`, and `file`.
The lockfile stayed unchanged.

| Command | Exit | Result |
|---|---:|---|
| `cargo fetch --locked` | 0 | Locked dependencies resolved |
| `cargo fmt --all --check` | 0 | Formatting passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | Passed |
| `cargo build --workspace --locked` | 0 | Debug build passed |
| `cargo build --workspace --release --locked` | 0 | Release build passed |
| `cargo test --workspace --locked` | 0 | 82 passed (53 unit, 29 integration), zero failed or ignored |
| `cargo test --workspace --release --locked --test native_elf_poc --test native_compilation_spike --test native_spike_harness` | 0 | 17 passed, including debug and optimized generated code |
| `LANGUAGE=ru LC_ALL=en_US.UTF-8 cargo test -p njc-test-harness --lib --locked artifacts::tests::inspect_object_and_executable_end_to_end -- --exact` | 101 | Reproduced on Day 6 before the correction |
| `LANGUAGE=ru LC_ALL=en_US.UTF-8 cargo test -p njc-test-harness --lib --locked artifacts::tests` | 0 | All 9 artifact unit tests passed after the correction |
| `LANGUAGE=ru LC_ALL=en_US.UTF-8 cargo test -p njc-test-harness --test native_spike_harness --locked day3_exit_42_fixture_debug_and_release -- --exact` | 0 | Both output profiles verified by the fixture |
| `cargo test -p njc-test-harness --locked` (five runs) | 0 each | 45 tests per run, including 39 unit and 6 integration |
| `bash -n scripts/coverage.sh` and `bash -n scripts/test-coverage-gate.sh` | 0 each | Shell syntax passed |
| `actionlint .github/workflows/ci.yml` | 0 | Passed with 1.7.12 on the unchanged workflow |
| `./scripts/test-coverage-gate.sh` | 0 | 14 passed |
| `./scripts/coverage.sh --unit` (before and after combined) | 0 each | Report-only results reproduced |
| `./scripts/coverage.sh` (two runs) | 0 each | Exact stable combined gate passed |
| `./scripts/coverage.sh --branch` (two runs) | 0 each | Exact nightly combined gate passed |
| `./scripts/coverage.sh --check-json target/llvm-cov/summary.json` | 0 | Stable export verified |
| `./scripts/coverage.sh --branch --check-json target/llvm-cov-branch/summary.json` | 0 | Nightly export verified |

Before both combined repeats, wrote an invalid `day7-stale.profraw` into
the corresponding profile directory. Both were removed and each repeated
JSON summary was byte-identical to its first run. The repeated unit export
was also byte-identical. Stable branch instrumentation is unavailable with
this strategy. No Test262 runs apply to the current milestone.

| Crate | Unit lines | Unit functions | Unit regions | Combined lines | Combined functions | Combined regions | Nightly branches |
|---|---:|---:|---:|---:|---:|---:|---:|
| cli | 0/3 | 0/1 | 0/3 | 3/3 | 1/1 | 3/3 | 0/0 |
| codegen | 241/250 | 34/34 | 213/221 | 250/250 | 34/34 | 221/221 | 16/16 |
| test-harness | 733/733 | 73/73 | 686/686 | 733/733 | 73/73 | 686/686 | 84/84 |
| **Workspace** | **974/986** | **107/108** | **899/910** | **986/986** | **108/108** | **910/910** | **100/100** |

Stable and nightly agree on the combined line, function, and region counts.
Eight scaffold crates had no executable source to measure. The unit-only
gaps are the real CLI entry point and the live linker driver's nonzero-exit
path, with assertions for diagnostics and stale output removal in integration
tests. The locale fix adds one covered line and two covered regions.

### Git and Week 2 readiness

At the initial Day 7 checkpoint, `origin/dev` still held Day 6 and the locale
correction had passed the local gate. After the maintainer authorized
publication, the Day 7 commits fast-forwarded `origin/dev` and passed both
remote workflows. The publication evidence is recorded below.

After authorization, begin with an ABI and linker experiment before
language implementation. Prove the 16-byte layout and SysV calls, ABI
version handling, rooted out-parameters, status 3 without unwinding or
runtime cleanup, and the supported PIE interpreter. Run ordinary and
instrumented Rust static archive linkage in debug and optimized profiles.
Verify that executing an emitted ELF subprocess contributes a fresh
`.profraw` that the matching LLVM tools can merge. Keep this profile-runtime
linkage evidence separate from compiler source coverage. Carry forward the
stable toolchain and activate the nightly check per ADR 0008 only after the
Week 2 start decision.

Then freeze the source-span and diagnostic interfaces, implement the strict
Oxc adapter with rejection tests, and connect minimal scope handling and a
verified IR to LLVM and the runtime. Exercise the CLI's first arithmetic and
print program through emitted ELF in both profiles. Compare observable
output and exit status against the version-checked Node oracle using trusted
fixtures. The existing PoC contains synthetic LLVM modules and does not
exercise this JavaScript pipeline.

### Day 7 publication and acceptance — 2026-12-01

Published the Day 7 fix and stabilization record with a fast-forward from
`76320c0d663b6649e17ae42df62f5599d133fea9` to
`cda60d72a8a0e1727241b53586c8a67e9b0f314a` on
`https://github.com/maybeizen/jsc.git`. Before pushing, verified a clean
working tree, the expected remote SHA and ancestry, both intended
Conventional Commits and their file list, and `git diff --check`. Gitleaks
8.30.1 scanned both incoming commits with zero leaks reported. The Git
push dry run succeeded.

| Event | Exact-SHA run | Jobs | Coverage artifacts |
|---|---|---|---|
| Push | [46752535439](https://github.com/maybeizen/jsc/actions/runs/46752535439) | Formatting, Clippy/build/test, and stable coverage passed. The manual-only job was skipped. | [coverage-reports](https://github.com/maybeizen/jsc/actions/runs/46752535439/artifacts/15542944214) (8,525 bytes) |
| Manual dispatch | [46752533448](https://github.com/maybeizen/jsc/actions/runs/46752533448) | Formatting, Clippy/build/test, stable coverage, and pinned-nightly branch coverage passed. | [coverage-reports](https://github.com/maybeizen/jsc/actions/runs/46752533448/artifacts/15542637955) (8,522 bytes), [coverage-branch-reports](https://github.com/maybeizen/jsc/actions/runs/46752533448/artifacts/15543108700) (8,210 bytes) |

Downloaded all three artifacts and compared production-file metrics with the
clean local worktree at `a0ccc835be38b9613f23b9ea69bf58a2da640f35`. The
published revision has identical code, toolchain, and workflow inputs.
All 11 production files matched across each JSON report and the line,
function, and branch totals in each LCOV report. Stable unit coverage was
974/986 lines, 107/108 functions, and 899/910 regions. Both combined gates
measured 986/986 lines, 108/108 functions, and 910/910 regions. Nightly
measured 100/100 branches. Stable branch measurement remains unavailable.

This evidence and the clean-checkout results satisfy the Week 1 acceptance
requirements. The Week 2 ABI, runtime linkage, and later provisional work
remain at their scheduled milestones. Stop at the Day 7 closeout and await
explicit authorization to begin Day 8.
