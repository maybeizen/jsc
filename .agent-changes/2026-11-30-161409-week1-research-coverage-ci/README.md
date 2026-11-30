# Week 1 Research: Coverage Tooling and CI Strategy

## Summary

Completed Week 1 research on GitHub Actions CI behavior and `cargo-llvm-cov 0.9.2` coverage tooling, documented actual command outputs and verified facts separately from proposals in `docs/research/week-01/coverage-and-ci.md`, and drafted `docs/adr/0008-coverage-and-ci-strategy.md` (`Status: Proposed`).

## Rationale

`GOAL.md` §13, §19.2, and §21 require verifying coverage tooling, exact flags, branch-coverage support, subprocess profile collection, and CI pipeline gaps empirically in Week 1 before introducing production code and hard coverage gates in Week 2.

## Affected files

- Created `docs/research/week-01/coverage-and-ci.md`
- Created `docs/adr/0008-coverage-and-ci-strategy.md`
- Created `.agent-changes/2026-11-30-161409-week1-research-coverage-ci/README.md`

No existing project files, workflows, scripts, or ADRs were modified.

## Verification

All checks were read-only local and GitHub CLI inspections executed on 2026-11-30 against `dev` (`4e8bcc839b45239d933f3f9cfbb2e451ac49ecd9`):

- `gh run list --limit 5 --json ...` and `gh run view 46348318081` / `46347300908` (with `--verbose`, `--json jobs`, and `--log`): verified both `CI` runs on `dev` succeeded (`57s` warm / `1m27s` cold), recorded per-step timings and `apt.llvm.org` LLVM 23 (`1:23.1.6~++...`) install behavior on `ubuntu-24.04`, and cataloged gaps vs. `GOAL.md` §13 and §21.3.
- `rustc --version` (`1.100.1`), `cargo --version` (`1.100.1`), `cargo llvm-cov --version` (`0.9.2`), and bundled `llvm-cov` / `llvm-profdata` (`23.1.5-rust-1.100.1-stable`): verified versions.
- `cargo llvm-cov --workspace --all-targets --summary-only`: exited `0`; `crates/cli/src/main.rs` 3/3 regions (100.00%), 1/1 functions (100.00%), 3/3 lines (100.00%), 0/0 branches (`-`).
- `cargo llvm-cov --workspace --lib --summary-only`: exited `0`; 0/0/0 (`-`) because library crates are empty stubs and `--lib` excludes `njc-cli`'s binary target.
- `cargo llvm-cov --workspace --all-targets --json --summary-only`: exited `0`; emitted `llvm.coverage.json.export` v3.1.0 with exact integer counts.
- `cargo llvm-cov --workspace --all-targets --lcov --output-path /tmp/njc-cov-test.lcov`: exited `0`; verified LCOV output and removed the temporary file.
- `cargo llvm-cov --workspace --all-targets --summary-only --fail-under-lines 100 --fail-under-regions 100 --fail-under-functions 100` and `--fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0`: both exited `0`. Verified via `cargo llvm-cov --help` that no `--fail-under-branches` / `--fail-uncovered-branches` flag exists in `0.9.2`.
- `cargo llvm-cov show-env --sh --branch` and `cargo llvm-cov --workspace --all-targets --branch --summary-only`: directly verified that `--branch` injects `-Z coverage-options=branch` and fails on pinned stable `1.100.1` with exit status `101` (`error: the option Z is only accepted on the nightly compiler`).
- `cargo llvm-cov show-env --export-prefix`: verified `LLVM_PROFILE_FILE` (`target/jsc-%p-%8m.profraw`) and subprocess profile collection for `crates/cli/tests/cli.rs`.

## Outstanding issues

- `docs/adr/0008-coverage-and-ci-strategy.md` is `Proposed` and awaits maintainer decisions on: (1) dedicated pinned-nightly `--branch` CI job vs. documented stable-only waiver, (2) activating `--fail-uncovered-* 0` in CI immediately vs. on first Week 2 production crate, and (3) CI action SHA pinning and replacing unpinned `llvm.sh`.
- Applying accepted changes to `.github/workflows/ci.yml`, `scripts/coverage.sh`, `docs/testing.md`, and `docs/adr/README.md` is deferred to a follow-up implementation batch after ADR review.
- Subprocess profile collection from generated executables linked against `libnjc_runtime.a` must be verified in the Week 2 compile-and-run spike.
