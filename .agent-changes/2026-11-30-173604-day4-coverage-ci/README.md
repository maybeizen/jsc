# Day 4 Coverage Enforcement & CI Hardening (`coverage-ci-agent`)

## Summary

Upgraded `scripts/coverage.sh` with a strict raw-integer-count coverage enforcement gate (zero missed lines, functions, and regions across all first-party production files, plus uninstrumented production file detection, `--check-json <path>`, and `--unit` modes), added a controlled 7-case self-test suite in `scripts/test-coverage-gate.sh`, documented local toolchain/branch-coverage feasibility in `docs/research/week-01/day4-coverage-and-ci.md`, and hardened `.github/workflows/ci.yml` with SHA-pinned GitHub Actions, minimal `apt.llvm.org` noble-23 installation, debug+release builds, and a mandatory `coverage` job with artifact upload.

## Rationale

`GOAL.md` §13 and §21 (and ADR 0008) require:
- 100% coverage of first-party testable production code enforced via exact raw integer counts (never rounding `99.99%` to `100%`), reported per crate and for the workspace, with separate unit-test and combined reports.
- Honest reporting when branch coverage is unavailable on stable `rustc 1.100.1` (`branches: unavailable (requires nightly toolchain)`), while automatically enforcing `branches missed == 0` when nightly `--branch` data is present.
- Hardened GitHub Actions CI with minimal permissions (`contents: read`), 40-character SHA-pinned third-party actions, minimal LLVM 23 package installation, and mandatory formatting, Clippy, debug/release builds, tests, and coverage gates.

## Affected files

- Modified: `scripts/coverage.sh`
- Created: `scripts/test-coverage-gate.sh` (executable)
- Modified: `.github/workflows/ci.yml`
- Created: `docs/research/week-01/day4-coverage-and-ci.md`
- Created: `.agent-changes/2026-11-30-173604-day4-coverage-ci/README.md`

## Verification

- `rustup toolchain list`: confirmed only `stable-x86_64-unknown-linux-gnu (default)` and `1.100.1-x86_64-unknown-linux-gnu (active)` are installed (`rust-toolchain.toml` unmodified).
- `gh api` SHA verification for all 4 GitHub Actions:
  - `actions/checkout@fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09` (`v5.1.0`)
  - `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0` (`v2.9.3`)
  - `taiki-e/install-action@073e1fd0bc889c9aee68dbaaa927cde1b5653a83` (`v2.90.11`)
  - `actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02` (`v4.6.2`)
- `.github/workflows/ci.yml` structural check via `python3`: passed (96 lines, 0 tabs, all 7 `uses:` SHA-pinned to 40 hex chars, all required checks and `permissions: contents: read` present; no PyYAML/Ruby installed locally).
- `./scripts/test-coverage-gate.sh`: **PASS** (7/7 self-tests passed: 100% pass + stable branches unavailable, fail on 99.99% / 9999/10000 lines even with `percent: 100.0`, fail on missed function, fail on missed region, fail on missing/uninstrumented `crates/cli/src/main.rs`, pass on nightly 0 missed branches, fail on nightly 1 missed branch).
- `./scripts/coverage.sh --unit`: **PASS** (exit 0; emitted `target/llvm-cov/unit-summary.json` and per-crate raw integer report).
- `./scripts/coverage.sh`: **PASS** (exit 0; emitted `target/llvm-cov/summary.json` and `target/llvm-cov/lcov.info`):
  - `cli`: 3/3 lines (miss=0), 1/1 functions (miss=0), 3/3 regions (miss=0)
  - `codegen`: 259/259 lines (miss=0), 35/35 functions (miss=0), 262/262 regions (miss=0)
  - `test-harness`: 1416/1416 lines (miss=0), 112/112 functions (miss=0), 1513/1513 regions (miss=0)
  - `WORKSPACE`: **1678/1678 lines (miss=0), 148/148 functions (miss=0), 1778/1778 regions (miss=0)** across all 11 expected production files; `branches: unavailable (requires nightly toolchain)`.

## Outstanding issues

- Branch coverage (`--branch`) requires a nightly Rust toolchain (`-Z coverage-options=branch`); a ready-to-enable pinned-nightly `coverage-branch` CI job design is documented in `docs/research/week-01/day4-coverage-and-ci.md` pending maintainer approval of ADR 0008 Option A vs. Option B.
- `.github/workflows/ci.yml` has been validated structurally via `python3` (PyYAML/Ruby not installed locally) and will be exercised end-to-end on GitHub Actions upon push to `dev`.
