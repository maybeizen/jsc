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

Install `cargo-llvm-cov` 0.9.2 with `cargo install cargo-llvm-cov --version 0.9.2 --locked`.
Stable Rust and its `llvm-tools-preview` component come from
`rust-toolchain.toml`. Install Python 3 and use the Node.js version in `.nvmrc`
for oracle tests.

```sh
./scripts/test-coverage-gate.sh
./scripts/coverage.sh --unit
./scripts/coverage.sh
rustup toolchain install "$(cat scripts/coverage-nightly.pin)" --profile minimal --component llvm-tools-preview
./scripts/coverage.sh --branch
```

| Command | Scope | Outputs |
|---|---|---|
| `./scripts/coverage.sh --unit` | Stable, workspace unit tests from `--lib --bins`, report-only | `target/llvm-cov/unit-summary.json` |
| `./scripts/coverage.sh` | Stable, all workspace targets, zero missed lines, functions, and regions | `target/llvm-cov/{summary.json,lcov.info}` |
| `./scripts/coverage.sh --branch` | Pinned nightly, all workspace targets, same zero-miss checks plus a nonzero branch total and zero missed branches | `target/llvm-cov-branch/{summary.json,lcov.info}` |

Each run cleans prior coverage profiles and invokes the workspace tests once.
The validator checks raw integer counts by production file, crate, and
workspace. A missing or uninstrumented executable source file fails the combined
gate. Source files under `crates/*/src/` define the production scope. Private
unit tests remain child modules of their production modules and live under
`crates/*/tests/unit/` so LLVM exports keep their counts outside production
totals. The stable report displays `branches: unavailable (requires nightly toolchain)`.
The nightly pin is `nightly-2026-11-25` in `scripts/coverage-nightly.pin`. See
[Day 6 branch-coverage measurements](research/week-01/day6-branch-coverage.md) for raw
counts, toolchain details, and missed-branch analysis.

To validate an existing LLVM JSON export from the current checkout, use
`./scripts/coverage.sh --check-json PATH`. Add `--branch` to require a
nonzero branch denominator. The 14-case self-test covers rounding, missing
production files, Rust source scanning, invalid nightly pins, and zero or
missed branch counts.

### CI

The SHA-pinned workflow runs on `ubuntu-24.04`. Pushes and pull requests
run formatting, locked Clippy, debug and release builds, workspace tests,
optimized native ELF tests, and the stable raw-count gate. The `coverage-reports`
artifact contains the unit and combined summaries and the combined LCOV report.
Only newer runs for the same PR cancel earlier runs. Pushes and manual runs
use their own concurrency groups.

The Week 1 nightly job (`coverage-branch`) runs on manual `workflow_dispatch` only and uploads
`coverage-branch-reports`. Day 6 `.github/workflows/ci.yml` changes are validated
locally with `actionlint` 1.7.12 and `pyyaml`, and remain **unverified remotely**
until pushed and dispatched. After maintainer authorization for Week 2, remove
the job's `if: github.event_name == 'workflow_dispatch'` condition and verify the
nightly gate on a PR to `dev`, as described in
[ADR 0008](adr/0008-coverage-and-ci-strategy.md).

Rust coverage measures the compiler and harness. Native execution fixtures
verify the generated x86-64 instructions and observable results.

## Test directories

| Directory | Purpose | Current Status (Week 1 / Day 6) |
|---|---|---|
| `tests/fixtures/` | Declarative `.njc-fixture` specifications | **Active:** `README.md` + 3 Day 3 native LLVM spike fixtures (`day3_exit_42`, `day3_arithmetic`, `day3_branching`) |
| `tests/integration/` | End-to-end compile/link/ELF/run suites | **Active:** `README.md`; Rust integration harnesses live in `crates/test-harness/tests/native_spike_harness.rs` and `crates/codegen/tests/native_compilation_spike.rs` |
| `tests/differential/` | Node.js oracle (`v26.13.1`) comparisons | **Deferred (Week 3+):** `README.md` only; `njc_test_harness::oracle` plumbing is ready |
| `tests/conformance/` | Pinned `tc39/test262` subset & manifests | **Deferred (Weeks 15–16):** `README.md` only; no placeholder compliance numbers |
| `tests/stress/` | GC stress, sanitizers, and fuzz corpora | **Deferred (Week 2+ / Week 9+):** `README.md` only; no placeholder stress tests |
