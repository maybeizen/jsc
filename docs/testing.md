# Testing

See `GOAL.md` §11 and §21 for the full verification and coverage policy, and
`docs/research/week-01/day4-verification-architecture.md` and
`docs/research/week-01/day4-coverage-and-ci.md` for the Day 4 verification and
coverage design notes. This document records the commands and infrastructure
that **currently work**.

## Quick checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

## Verification architecture

NativeJS (`njc`) uses a layered verification architecture (`njc-test-harness` +
workspace suites) because Rust source coverage never measures LLVM-emitted
machine code (`GOAL.md` §21.1):

1. **Rust unit tests (`#[cfg(test)]`)**: Exercise internal logic, error
   formatting, fixture parsing, subprocess timeout/cleanup, ELF validators, and
   oracle version/sandbox adapters.
2. **IR & codegen verification**: `njc-codegen` verifies LLVM modules before
   and between optimization passes (`set_verify_each(true)`) and emits
   deterministic ELF64 x86-64 objects.
3. **Native artifact inspection (`njc_test_harness::artifacts`)**: Verifies
   compiled `.o` files (`readelf -h`: `ELF64`, `X86-64`, `REL`) and linked
   executables (`file`, `readelf -h` `DYN`/`EXEC`, `nm -n --defined-only`
   global `T` symbols, and static `readelf -d` `DT_NEEDED` SONAME inspection
   with zero `llvm`, `node`, `v8`, `javascriptcore`, `quickjs`,
   `spidermonkey`, or `mozjs` linkage — avoiding `ldd` dynamic-loader
   execution on untrusted artifacts).
4. **Isolated native execution (`njc_test_harness::workspace`, `runner`)**:
   Runs compiled executables directly via `Command` (never via a shell), with
   per-test unique `TestWorkspace` directories (optional `preserve_on_drop` for
   failure post-mortems), clean environments (`EnvMode::Clean`), concurrent
   `stdout`/`stderr` draining (preventing pipe deadlocks), and Unix
   process-group (`process_group(0)`) termination (`SIGKILL` to the entire
   process group on both timeout and early child exit; note that descendants
   calling `setsid()`/`setpgid()` while retaining open pipes are an explicit
   documented limitation).
5. **Declarative fixtures (`njc_test_harness::fixture`)**: Line-oriented
   `key = value` `.njc-fixture` files with optional `--- source ---` payloads
   supporting `name`, `expected_exit`, `expected_stdout`, `expected_stderr`,
   `expect_compile_error`, `expected_diagnostic`, `features`, `timeout_ms`,
   `opt_level` (`debug` | `release` | `both`), and `oracle` (`none` | `node`).
6. **Node.js differential oracle (`njc_test_harness::oracle`)**: Testing
   dependency **only** (`GOAL.md` §2, §11; never linked into `njc` or emitted
   binaries). `NodeOracle` verifies pinned `node --version` (host `v26.13.1`)
   and executes strict-mode scripts inside `vm.runInNewContext` with
   `NO_COLOR=1`, primitive `String(v)` `console.log`, and zero Node/CommonJS
   globals (`module`, `require`, `exports`, `process`, `Buffer` are
   `undefined`; top-level `return` is a `SyntaxError`).
7. **Deferred layers (Week 2+)**:
   - **Differential JS comparison** (`tests/differential/`): deferred until JS
     frontend, IR, lowering, and runtime land (Week 3+).
   - **Conformance (`tc39/test262`)** (`tests/conformance/`): pinned commit SHA
     acquisition, frontmatter filtering, and strict 5-bucket reporting
     (`passed`, `failed`, `skipped`, `unsupported`, `harness-error`); deferred
     until synchronous language & runtime milestones land (Weeks 15–16).
   - **Stress, property-based testing, fuzzing, and mutation testing**
     (`tests/stress/`): `proptest`, `cargo-fuzz`, `cargo-mutants`, Miri, and
     ASan/UBSan are explicitly deferred until Week 2+ compiler/runtime code
     exists (no speculative dependencies in Week 1).

## Coverage

Requires `cargo-llvm-cov` 0.9.2 (`cargo install cargo-llvm-cov --version 0.9.2 --locked`),
`llvm-tools-preview` (installed via `rust-toolchain.toml`), and `python3`.

```sh
./scripts/coverage.sh                      # combined workspace coverage + strict 100% raw-count gate
./scripts/coverage.sh --unit               # unit-test-only (--workspace --lib --bins) report
./scripts/coverage.sh --check-json <PATH>  # verify an existing llvm-cov JSON export without running cargo
./scripts/test-coverage-gate.sh            # controlled 7-case self-test of the raw-count gate
```

Verified Day 4/5 enforcement behavior (`docs/research/week-01/day4-coverage-and-ci.md`, `docs/reviews/week-01-acceptance.md`):
- `./scripts/coverage.sh` cleans stale `.profraw` files via `cargo llvm-cov clean --workspace --locked`, runs `cargo llvm-cov --workspace --all-targets --locked --no-report`
  once, generates `target/llvm-cov/summary.json` and `target/llvm-cov/lcov.info`,
  and validates **exact raw integer counts** (`missed == 0`, never rounded
  percentages) for `lines`, `functions`, and `regions` across every first-party
  production file in `crates/*/src/**/*.rs` (excluding `tests/` and third-party
  dependencies). Current post-fix combined totals: **1745/1745 lines**, **154/154 functions**, **1839/1839 regions** (`miss=0`, `11/11` production files).
- Automatically scans `crates/*/src/**/*.rs` (ignoring comments, string/char/byte-char
  literals, and `#[cfg(test)]` items while preserving lifetimes, plus always requiring
  `crates/cli/src/main.rs`) and fails if any expected production file is missing
  or uninstrumented in the coverage JSON.
- `./scripts/coverage.sh --unit` cleans stale `.profraw` files, runs `--workspace --lib --bins --locked`,
  writes `target/llvm-cov/unit-summary.json`, and prints per-crate raw counts
  in report-only mode (combined coverage is the hard release gate per
  `GOAL.md` §21.1). Current clean unit-only totals: **1671/1745 lines**, **146/154 functions**, **1761/1839 regions**.
- `./scripts/test-coverage-gate.sh` verifies **9** synthetic JSON/workspace scenarios in a
  temporary directory: 100% pass + stable branch-unavailable notice, `99.99%`
  (`9999/10000` with `percent: 100.0`) failure, missed function failure, missed
  region failure, missing/uninstrumented `crates/cli/src/main.rs` failure,
  nightly 0-missed branches pass, nightly 1-missed branch failure, plus Rust
  char/byte-char literal & lifetime scanner regression tests.

### CI status

`.github/workflows/ci.yml` defines three jobs on `ubuntu-24.04` with
`permissions: { contents: read }`, all third-party actions pinned to 40-char
commit SHAs, and minimal LLVM 23 apt packages (`clang-23`, `lld-23`,
`llvm-23-dev`, `libpolly-23-dev`, `libzstd-dev`):
- `fmt`: `cargo fmt --all --check`
- `check`: `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  debug build, release build, and `cargo test --workspace --locked`
- `coverage`: installs `cargo-llvm-cov@0.9.2`, runs
  `./scripts/test-coverage-gate.sh`, `./scripts/coverage.sh --unit`, and
  `./scripts/coverage.sh`, and uploads `target/llvm-cov/{summary.json,unit-summary.json,lcov.info}`
  artifacts.

GitHub Actions run `46529689244` on `origin/dev` (`b8698c8`, `2026-11-30T22:42:11Z`, `2m28s`) passed all three jobs (`fmt`, `check`, `coverage`) and uploaded `coverage-reports` (`10,898` bytes). Day 5 corrective commits are verified locally on `dev` and await maintainer authorization before pushing to `origin/dev`.

### Known limitations

- **Branch coverage** (`--branch`) injects `-Z coverage-options=branch` and
  fails on pinned stable `1.100.1` with exit status `101`. On stable Rust,
  `./scripts/coverage.sh` explicitly prints
  `branches: unavailable (requires nightly toolchain)` and never claims 100%
  branch coverage. Whenever branch counts are present (e.g., via the optional
  pinned-nightly CI job blueprint in `docs/research/week-01/day4-coverage-and-ci.md`),
  `./scripts/coverage.sh --check-json` automatically enforces `branches missed == 0`.
- **Generated machine code**: Rust source coverage measures compiler, runtime,
  and harness Rust code only; native ELF execution fixtures cover emitted
  x86-64 code paths (`GOAL.md` §21.1).

## Test directories

| Directory | Purpose | Current Status (Week 1 / Day 4) |
|---|---|---|
| `tests/fixtures/` | Declarative `.njc-fixture` specifications | **Active:** `README.md` + 3 Day 3 native LLVM spike fixtures (`day3_exit_42`, `day3_arithmetic`, `day3_branching`) |
| `tests/integration/` | End-to-end compile/link/ELF/run suites | **Active:** `README.md`; Rust integration harnesses live in `crates/test-harness/tests/native_spike_harness.rs` and `crates/codegen/tests/native_compilation_spike.rs` |
| `tests/differential/` | Node.js oracle (`v26.13.1`) comparisons | **Deferred (Week 3+):** `README.md` only; `njc_test_harness::oracle` plumbing is ready |
| `tests/conformance/` | Pinned `tc39/test262` subset & manifests | **Deferred (Weeks 15–16):** `README.md` only; no placeholder compliance numbers |
| `tests/stress/` | GC stress, sanitizers, and fuzz corpora | **Deferred (Week 2+ / Week 9+):** `README.md` only; no placeholder stress tests |
