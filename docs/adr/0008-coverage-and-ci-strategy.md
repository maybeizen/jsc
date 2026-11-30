# ADR 0008: Coverage and CI strategy

- **Status:** Proposed
- **Date:** 2026-11-30
- **Owner:** maintainer (CI configuration and coverage gates have a single owner per GOAL.md §19.3)

## Context

`GOAL.md` §11, §13, and §21 establish strict verification, CI, and coverage
requirements:

- **100% coverage of first-party testable production code** across line,
  function, and region metrics — plus branch coverage wherever instrumentation
  supports reliable branch measurement — reported separately per crate and for
  the workspace, with no rounding of `99.99%` to `100%` (`GOAL.md` §21).
- Separate unit-test (`--lib`) and combined unit+integration coverage reports,
  versioned coverage scripts, machine-readable reports, subprocess profile
  collection, and an explicit boundary separating Rust source coverage from
  LLVM-generated native machine code (`GOAL.md` §21.1).
- GitHub Actions CI covering formatting, Clippy, workspace tests, native
  integration tests (debug and release), coverage gates, and pinned conformance
  subsets, with pinned action versions, minimal permissions, and dependency
  caching (`GOAL.md` §13, §21.3).

Week 1 empirical measurements recorded in
[`docs/research/week-01/coverage-and-ci.md`](../research/week-01/coverage-and-ci.md)
established the following constraints:

1. Pinned stable `rustc 1.100.1` + `cargo-llvm-cov 0.9.2` + bundled
   `llvm-tools-preview` (`LLVM 23.1.5`) cleanly produces line, region, and
   function coverage in terminal summary, `llvm.coverage.json.export` v3.1.0,
   and LCOV formats, and already collects subprocess profiles from
   `crates/cli/tests/cli.rs` via `LLVM_PROFILE_FILE`.
2. `cargo-llvm-cov 0.9.2` supports exact integer zero-uncovered gates
   (`--fail-uncovered-lines 0`, `--fail-uncovered-regions 0`,
   `--fail-uncovered-functions 0`), which avoid floating-point rounding
   ambiguity, but does **not** expose `--fail-under-branches` or
   `--fail-uncovered-branches`.
3. Passing `--branch` on pinned stable `1.100.1` fails immediately (exit `101`)
   because `cargo-llvm-cov` injects `-Z coverage-options=branch`, which is
   rejected by stable `rustc`.
4. GitHub Actions `CI` on `ubuntu-24.04` currently passes (`57s` warm / `1m27s`
   cold), has minimal `contents: read` permissions, and caches Rust builds via
   `Swatinem/rust-cache@v2`, but currently:
   - uses mutable action tags (`@v5`, `@v2`) instead of commit SHAs;
   - fetches and executes unpinned `https://apt.llvm.org/llvm.sh` (installing
     unused `lldb-23` and `clangd-23`, ~25s per job);
   - has no coverage job or artifact upload yet.

## Alternatives

### Branch coverage measurement

1. **Dedicated pinned-nightly CI job for `--branch` (proposed).** Primary
   builds, tests, and line/region/function gates remain on pinned stable
   `1.100.1`. A separate CI job pinned to an explicit nightly date
   (`nightly-YYYY-MM-DD`, bumped intentionally alongside toolchain reviews)
   runs `cargo +nightly-... llvm-cov --workspace --all-targets --branch --json`
   and enforces `branches.notcovered == 0` via JSON inspection.
   - *Pros:* Satisfies `GOAL.md` §21 branch coverage without destabilizing the
     primary stable toolchain; isolates nightly churn to one explicit job.
   - *Cons:* Adds one extra CI job and requires maintaining a pinned nightly
     date; rare nightly regressions can require bumping the nightly pin.
2. **Stable-only coverage with documented branch waiver.** Measure only line,
   region, and function coverage on stable `1.100.1`, documenting branch
   coverage as unavailable under `GOAL.md` §21.1 until `-Z coverage-options=branch`
   stabilizes.
   - *Pros:* Single toolchain; simplest CI.
   - *Cons:* Leaves compound boolean / short-circuit branch paths unmeasured in
     CI despite reliable nightly instrumentation existing today.
3. **Switch the whole workspace to nightly Rust.** Rejected: violates `GOAL.md`
   §4 ("Use stable Rust").

### Coverage gate enforcement mechanism

1. **Exact integer gates (`--fail-uncovered-* 0`) + JSON per-crate validator
   (proposed).** Guarantees `99.99%` can never round to `100%`, reports each
   metric per crate and for the workspace, and supports branch checking on the
   JSON export.
2. **Percentage flags (`--fail-under-* 100`) only.** Rejected as sole gate:
   cannot report per-crate aggregates, cannot check branches, and relies on
   percentage comparisons rather than exact zero-uncovered counts.

### CI LLVM 23 installation and action pinning

1. **SHA-pinned actions + explicit minimal `apt.llvm.org` install (proposed).**
   Pin all GitHub Actions to full 40-character commit SHAs with version
   comments, and configure the `apt.llvm.org` noble-23 repository directly to
   install only `clang-23`, `lld-23`, `llvm-23-dev`, `libpolly-23-dev`, and
   `libzstd-dev`.
2. **Keep mutable tags and `wget llvm.sh`.** Rejected: violates `GOAL.md` §13
   ("pin action versions") and runs an unverified remote shell script installing
   unneeded packages.

## Decision

1. **Stable coverage baseline and hard gate (`rustc 1.100.1` + `cargo-llvm-cov 0.9.2`):**
   - `scripts/coverage.sh` (once updated in an implementation batch) runs tests
     with `--no-report` and emits:
     - a unit-only summary (`--workspace --lib`),
     - a combined workspace summary (`--workspace --all-targets`),
     - machine-readable `llvm.coverage.json.export` (`target/llvm-cov/summary.json`)
       and LCOV (`target/llvm-cov/lcov.info`) reports.
   - Enforce **exact zero uncovered items** on combined production coverage via
     `--fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0`
     plus a checked-in JSON validator that prints per-crate and workspace
     metrics (`lines`, `regions`, `functions`, and `branches` when present) and
     fails if any non-excluded first-party production file has `notcovered > 0`.
   - Exclude third-party dependencies and test fixture sources from production
     denominators; include all workspace crates (`cli`, `frontend`, `semantics`,
     `ir`, `lowering`, `optimize`, `codegen`, `runtime-abi`, `runtime`,
     `diagnostics`, and `test-harness`). Any narrow source-range exclusion
     requires explicit maintainer approval, rationale, and compensating tests
     (`GOAL.md` §21.1).

2. **Branch coverage via dedicated pinned-nightly job (subject to maintainer approval):**
   - Run a separate CI job using an explicitly pinned nightly toolchain
     (`nightly-YYYY-MM-DD`, with `llvm-tools-preview`) executing
     `cargo-llvm-cov 0.9.2` with `--branch --json` and enforcing
     `branches.notcovered == 0` via the JSON validator.
   - If the maintainer selects Alternative 2 instead, record the formal waiver
     in `docs/testing.md` with owner and remediation trigger (stabilization of
     `-Z coverage-options=branch`), and never report branch coverage as 100%
     while unmeasured.

3. **Subprocess profile collection and native-code boundary:**
   - Preserve `LLVM_PROFILE_FILE` (with `%p` and `%m` specifiers) across all
     subprocess invocations in `njc-cli` and `njc-test-harness` tests.
   - Once `njc-runtime` links into generated executables (Week 2+), support an
     opt-in coverage-instrumented runtime archive when `CARGO_LLVM_COV=1` so
     native integration subprocesses contribute runtime coverage; normal
     `njc build` outputs remain uninstrumented.
   - Explicitly treat LLVM-generated x86-64 machine code as outside Rust source
     coverage (`GOAL.md` §21.1); verify generated control-flow and semantics via
     native integration fixtures (debug and `--release`), pinned Node.js
     differential tests, pinned Test262 conformance, and GC/sanitizer stress
     suites.

4. **GitHub Actions CI pipeline structure (`.github/workflows/ci.yml`):**
   - Pin every third-party action (`actions/checkout`, `Swatinem/rust-cache`,
     `actions/upload-artifact`) to a full 40-character commit SHA with a
     trailing `# vX.Y.Z` comment. Retain top-level `permissions: { contents: read }`.
   - Replace `wget https://apt.llvm.org/llvm.sh` with explicit `apt.llvm.org`
     noble-23 repository setup installing only `clang-23`, `lld-23`,
     `llvm-23-dev`, `libpolly-23-dev`, and `libzstd-dev`.
   - **PR / push checks (fast, required before merge):**
     1. `fmt`: `cargo fmt --all --check`
     2. `check`: `cargo clippy --workspace --all-targets --locked -- -D warnings`,
        `cargo test --workspace --locked`, and `cargo build --workspace --release --locked`
        (expanding to debug + release native integration and active-milestone
        conformance subsets as milestones land).
     3. `coverage`: stable `1.100.1` `cargo-llvm-cov 0.9.2` unit + combined
        reports, per-crate JSON validation with zero uncovered lines/regions/functions,
        and artifact upload (`summary.json`, `lcov.info`).
     4. `coverage-branch` (if Option A is approved): pinned-nightly `--branch`
        JSON check and artifact upload.
   - **Scheduled / dedicated CI jobs (added with their respective milestones):**
     extended GC stress tests, sanitizers, Miri (for Rust-only components),
     fuzzing, and periodic mutation testing (`GOAL.md` §13, §21.2, §21.3).

## Consequences

- **Positive:**
  - Enforces `GOAL.md` §21 with exact integer counts (no `99.99%` rounding)
    from the start of Week 2 production code.
  - Keeps primary compilation and testing strictly on pinned stable `1.100.1`
    while providing a clean path to branch coverage.
  - Eliminates mutable action tags and unverified remote script execution in CI,
    and trims unused LLVM packages (`lldb-23`, `clangd-23`) from runner setup.
  - Makes the Rust-coverage vs. generated-native-code boundary explicit so
    semantic verification is never conflated with Rust line coverage.
- **Negative / trade-offs:**
  - Installing `cargo-llvm-cov 0.9.2` in CI (via cached binary or
    `cargo install --locked`) adds initial setup complexity and one additional
    job's runner time.
  - Maintaining a pinned nightly date for `coverage-branch` (if adopted)
    requires occasional manual pin bumps when nightly changes.
  - Instrumenting `libnjc_runtime.a` for subprocess coverage requires verifying
    profile-runtime linkage with `clang-23` during the Week 2 native spike.

## Migration

This ADR is `Proposed`; no workflow or script files are modified until accepted.
Upon acceptance, a dedicated CI/tooling implementation batch will:

1. Update `.github/workflows/ci.yml` with SHA-pinned actions, minimal LLVM 23
   apt installation, the `coverage` job (and `coverage-branch` if approved),
   and artifact uploads.
2. Update `scripts/coverage.sh` and add the per-crate JSON validator script
   (exercised by its own tests).
3. Update `docs/testing.md` and `docs/adr/README.md` to reflect the accepted
   commands, thresholds, and branch-coverage decision.

Reversal: CI jobs and `scripts/coverage.sh` flags can be adjusted independently
without affecting compiler or runtime source code.

## Tests

- **Local verification (already verified on scaffold):**
  - `cargo llvm-cov --workspace --all-targets --summary-only --fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0` exits `0`.
  - `cargo llvm-cov --workspace --all-targets --json --summary-only` emits valid
    `llvm.coverage.json.export` v3.1.0 with `notcovered == 0` for lines,
    regions, and functions.
  - `cargo llvm-cov --workspace --all-targets --branch --summary-only` on
    stable `1.100.1` fails with exit `101` (`the option Z is only accepted on
    the nightly compiler`), falsifying any claim that stable supports `--branch`.
- **Falsification tests for implementation batch:**
  - Temporarily introducing a 1-line uncovered branch in a test fixture must
    cause `--fail-uncovered-lines 0` and the JSON validator to exit non-zero.
  - Running `crates/cli/tests/cli.rs` under `cargo llvm-cov` must attribute
    subprocess execution to `crates/cli/src/main.rs` (0 missed lines).
  - Running the updated GitHub Actions workflow on a PR to `dev` must pass
    `fmt`, `check`, and `coverage` (plus `coverage-branch` if enabled) and
    attach `summary.json` and `lcov.info` artifacts.
