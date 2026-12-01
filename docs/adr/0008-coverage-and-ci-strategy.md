# ADR 0008: Coverage and CI strategy

- **Status:** Accepted
- **Date:** 2026-11-30
- **Owner:** maintainer (CI configuration and coverage gates have a single owner per GOAL.md §19.3)

## Acceptance record

- **Accepted on:** 2026-11-30 (Week 1 Day 6 maintainer decision).
- **Selected option:** **Option A** — dedicated pinned-nightly `coverage-branch` job (`scripts/coverage-nightly.pin` + `./scripts/coverage.sh --branch`), keeping the primary build, test, Clippy, and line/function/region coverage gates strictly on pinned stable `1.100.1` (`rust-toolchain.toml`).
- **Day 6 implementation:** `./scripts/coverage.sh --branch`, `scripts/coverage-nightly.pin` (`nightly-2026-11-25`), extended `scripts/test-coverage-gate.sh` (14 self-tests), and hardened `.github/workflows/ci.yml` (OL4 `timeout-minutes` + PR-only `concurrency` cancellation, `.nvmrc` `actions/setup-node` pin, and dormant `workflow_dispatch`-only `coverage-branch` job).
- **Evidence:** [Day 6 coverage measurements](../research/week-01/day6-coverage-and-ci.md) and the [Week 1 closeout](../reviews/week-01-acceptance.md#17-day-6-closeout--2026-11-30).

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
4. GitHub Actions `CI` on `ubuntu-24.04` was initially scaffolded with mutable
   action tags (`@v5`, `@v2`), unpinned `https://apt.llvm.org/llvm.sh`, and no
   coverage job. In Day 4, `.github/workflows/ci.yml` was hardened with
   40-character SHA-pinned actions (`actions/checkout`, `Swatinem/rust-cache`,
   `taiki-e/install-action` for `cargo-llvm-cov@0.9.2`, and
   `actions/upload-artifact`), explicit minimal `apt.llvm.org` noble-23
   packages, and a dedicated `coverage` job enforcing the raw-count gate; live
   GitHub Actions run `46529689244` on `origin/dev` (`b8698c8`) passed all
   three jobs (`fmt`, `clippy + build + test`, and `coverage (100% raw-count
   gate)`) in `2m28s` and uploaded `coverage-reports` (`10,898` bytes).

## Alternatives

### Branch coverage measurement

1. **Dedicated pinned-nightly CI job for `--branch` (accepted — Option A).** Primary
   builds, tests, and line/region/function gates remain on pinned stable
   `1.100.1`. A separate CI job (`coverage-branch`) pinned to an explicit nightly
   date in `scripts/coverage-nightly.pin` (`nightly-2026-11-25`, bumped
   intentionally alongside toolchain reviews) runs
   `./scripts/coverage.sh --branch` (`cargo +<pin> llvm-cov --workspace --all-targets --locked --branch`)
   in an isolated target directory (`target/llvm-cov-branch/`) and enforces
   `branches.notcovered == 0` (and `branches.count > 0`) plus zero missed
   lines/functions/regions via the JSON validator.
   - *Pros:* Satisfies `GOAL.md` §21 branch coverage without destabilizing the
     primary stable toolchain; isolates nightly churn to one explicit job.
   - *Cons:* Adds one extra CI job and requires maintaining a pinned nightly
     date; `static.rust-lang.org` nightly retention/garbage-collection requires
     periodic re-pinning.
2. **Stable-only coverage with documented branch waiver (rejected — Option B).**
   Measure only line, region, and function coverage on stable `1.100.1`,
   documenting branch coverage as unavailable under `GOAL.md` §21.1 until
   `-Z coverage-options=branch` stabilizes.
   - *Rejected:* Leaves compound boolean / short-circuit branch paths unmeasured
     in CI despite reliable nightly instrumentation existing today.
3. **Switch the whole workspace to nightly Rust.** Rejected: violates `GOAL.md`
   §4 ("Use stable Rust").

### Coverage gate enforcement mechanism

1. **Exact integer gates (`--fail-uncovered-* 0`) + JSON per-crate validator
   (accepted).** Guarantees `99.99%` can never round to `100%`, reports each
   metric per crate and for the workspace, and supports branch checking on the
   JSON export.
2. **Percentage flags (`--fail-under-* 100`) only.** Rejected as sole gate:
   cannot report per-crate aggregates, cannot check branches, and relies on
   percentage comparisons rather than exact zero-uncovered counts.

### CI LLVM 23 installation and action pinning

1. **SHA-pinned actions + explicit minimal `apt.llvm.org` install (accepted).**
   Pin all GitHub Actions to full 40-character commit SHAs with version
   comments, and configure the `apt.llvm.org` noble-23 repository directly to
   install only `clang-23`, `lld-23`, `llvm-23-dev`, `libpolly-23-dev`, and
   `libzstd-dev`.
2. **Keep mutable tags and `wget llvm.sh`.** Rejected: violates `GOAL.md` §13
   ("pin action versions") and runs an unverified remote shell script installing
   unneeded packages.

## Decision

1. **Stable coverage baseline and hard gate (`rustc 1.100.1` + `cargo-llvm-cov 0.9.2`):**
   - `scripts/coverage.sh` cleans workspace coverage artifacts via
     `cargo llvm-cov clean --workspace --locked` before each run (preventing
     stale `.profraw` contamination across consecutive runs), runs tests once
     with `--no-report`, and supports:
     - a unit-test-only report (`./scripts/coverage.sh --unit`, running
       `--workspace --lib --bins --locked` and emitting
       `target/llvm-cov/unit-summary.json` in report-only mode),
     - a combined workspace gate (`./scripts/coverage.sh`, running
       `--workspace --all-targets --locked` and emitting terminal summary,
       `target/llvm-cov/summary.json`, and `target/llvm-cov/lcov.info`), and
     - standalone JSON verification (`./scripts/coverage.sh --check-json <PATH>`).
   - Enforce **exact zero uncovered items** on combined production coverage via
     the embedded Python 3 raw-count validator in `scripts/coverage.sh` (never
     reading rounded percentages), which prints per-crate and workspace raw
     integer counts (`lines`, `functions`, `regions`, and `branches` when
     present), dynamically discovers expected production files under
     `crates/*/src/**/*.rs` (plus `crates/cli/src/main.rs`), fails on any
     missing/uninstrumented file or `missed != 0`, and explicitly prints
     `branches: unavailable (requires nightly toolchain)` when `branches.count == 0`.
   - `scripts/test-coverage-gate.sh` self-tests the validator against synthetic
     JSON reports (100% pass, `99.99%` `9999/10000` rejection, missed function,
     missed region, missing production file, nightly branch 0/1 missed, and
     Rust char/byte-char literal + lifetime source scanning).
   - Exclude third-party dependencies and test sources from production
     denominators. Private unit modules live under `crates/*/tests/unit/`.
     Production reports include executable source from all workspace crates (`cli`, `frontend`, `semantics`,
     `ir`, `lowering`, `optimize`, `codegen`, `runtime-abi`, `runtime`,
     `diagnostics`, and `test-harness`). Any narrow source-range exclusion
     requires explicit maintainer approval, rationale, and compensating tests
     (`GOAL.md` §21.1).

2. **Branch coverage via dedicated pinned-nightly job (Option A — accepted):**
   - `scripts/coverage-nightly.pin` pins `nightly-2026-11-25` (`rustc 1.102.0-nightly (739adecd4 2026-11-24)`, LLVM `23.1.6`, linking against system LLVM `23.1.5`).
   - `./scripts/coverage.sh --branch` validates the single-line `nightly-YYYY-MM-DD` pin, isolates artifacts in `CARGO_TARGET_DIR=target/llvm-cov-branch/`, cleans stale `.profraw` data before running, and invokes `cargo +<pin> llvm-cov --workspace --all-targets --locked --branch`. `cargo-llvm-cov 0.9.2` injects `-C instrument-coverage -Z coverage-options=branch --cfg=coverage --cfg=coverage_nightly`.
   - In `--branch` mode, the validator enforces `missed == 0` for `branches` **and** `lines`, `functions`, and `regions`, and fails if `branches.count == 0` (preventing silently uninstrumented runs from passing).
   - **Retention and reproducibility risk:** Unlike stable releases, dated nightlies on `static.rust-lang.org` are subject to S3 lifecycle pruning/garbage collection. Mitigation: verify `https://static.rust-lang.org/dist/<date>/channel-rust-nightly.toml` lists `llvm-tools-preview` for `x86_64-unknown-linux-gnu` before pinning, keep the pin isolated in `scripts/coverage-nightly.pin` (never in `rust-toolchain.toml`), and re-pin periodically alongside toolchain reviews (or immediately if a pinned date is pruned).
   - **Week 1 status:** `coverage-branch` in `.github/workflows/ci.yml` is dormant (`if: github.event_name == 'workflow_dispatch'`) so it does not affect required PR checks pending Week 2 activation.
   - **Week 2 activation checklist:** (1) confirm `./scripts/coverage.sh --branch` passes locally with zero missed branches; (2) remove the `if: github.event_name == 'workflow_dispatch'` line on `coverage-branch` in `.github/workflows/ci.yml`; (3) verify `coverage-branch` passes on a PR to `dev`.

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
     `taiki-e/install-action` for `cargo-llvm-cov@0.9.2`, and
     `actions/upload-artifact`) to a full 40-character commit SHA with a
     trailing `# vX.Y.Z` comment. Retain top-level `permissions: { contents: read }`.
   - Replace `wget https://apt.llvm.org/llvm.sh` with explicit `apt.llvm.org`
     noble-23 repository setup installing only `clang-23`, `lld-23`,
     `llvm-23-dev`, `libpolly-23-dev`, and `libzstd-dev`.
   - **PR / push checks (fast, required before merge):**
     1. `fmt` (`timeout-minutes: 5`): `cargo fmt --all --check`
     2. `check` (`timeout-minutes: 15`): installs pinned Node.js via `actions/setup-node` (`node-version-file: .nvmrc`), LLVM 23, `Swatinem/rust-cache`, and runs `cargo clippy --workspace --all-targets --locked -- -D warnings`,
        `cargo build --workspace --locked` (debug),
        `cargo build --workspace --release --locked` (release), and
        `cargo test --workspace --locked`
        followed by optimized native ELF integration tests. Active conformance
        subsets will be added as milestones land.
     3. `coverage` (`timeout-minutes: 15`): installs pinned Node.js via `.nvmrc`, `cargo-llvm-cov@0.9.2` via SHA-pinned
        `taiki-e/install-action`, runs `./scripts/test-coverage-gate.sh`,
        `./scripts/coverage.sh --unit`, and `./scripts/coverage.sh`, and
        uploads `summary.json`, `unit-summary.json`, and `lcov.info` artifacts.
     4. `coverage-branch` (`timeout-minutes: 15`, dormant in Week 1 via `if: github.event_name == 'workflow_dispatch'`): installs pinned Node.js via `.nvmrc`, installs the pinned nightly from `scripts/coverage-nightly.pin`, runs `./scripts/coverage.sh --branch`, and uploads `target/llvm-cov-branch/{summary.json,lcov.info}`.
   - **Concurrency:** Top-level `concurrency` groups PR runs by PR number and cancels superseded runs for that PR. Push and manual runs use distinct run IDs.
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
  - Maintaining a pinned nightly date for `coverage-branch`
    requires occasional manual pin bumps when nightly changes.
  - Instrumenting `libnjc_runtime.a` for subprocess coverage requires verifying
    profile-runtime linkage with `clang-23` during the Week 2 native spike.

## Migration

The stable gate was introduced on Day 4. Day 6 added the nightly pin,
`./scripts/coverage.sh --branch`, and the manual GitHub Actions job.
The Week 2 activation checklist is part of the decision above.

## Verification

The [testing guide](../testing.md) lists the coverage commands. The
[Day 6 branch-coverage research note](../research/week-01/day6-branch-coverage.md)
records raw stable-vs-nightly counts, coverage-gate self-tests, repeated-run
integrity checks, and what is verified locally vs. unverified remotely.
