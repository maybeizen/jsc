# Day 4: Fixture Parser, Test Directory Docs, and Native Spike Integration Tests

## Summary

- Implemented `crates/test-harness/src/fixture.rs` with zero new dependencies, zero `unsafe` blocks, and full rustdoc:
  - Line-oriented `key = value` metadata parser (`parse_fixture_str`, `parse_fixture_file`) with `#` comments, blank lines, optional `--- source ---` separator, string escape handling (`\n`, `\t`, `\\`), and support for `name`, `expected_exit`, `expected_stdout`, `expected_stderr`, `expect_compile_error`, `expected_diagnostic`, `features`, `timeout_ms`, `opt_level`, and `oracle`.
  - Outcome verifier (`verify_outcome`) checking normal exit status, `stdout`, and `stderr`, rejecting signal termination, mismatches, and compile-error fixtures with `FixtureError::OutcomeMismatch`.
  - Unit tests covering all variants, parser errors, escape handling, file I/O errors, and `verify_outcome` pass/fail paths.
- Created Day 3 native spike fixture specs (`tests/fixtures/day3_exit_42.njc-fixture`, `tests/fixtures/day3_arithmetic.njc-fixture`, `tests/fixtures/day3_branching.njc-fixture`).
- Documented test directory responsibilities, naming conventions, and active/deferred status in `tests/{fixtures,integration,differential,conformance,stress}/README.md`.
- Implemented `crates/test-harness/tests/native_spike_harness.rs` exercising Day 3 native LLVM experiments (exit-42, arithmetic, helper function call, conditional branching) across both `OptLevel::Debug` and `OptLevel::Release`, plus concurrent multi-threaded isolated workspace compilation/execution and failure-artifact preservation (`preserve_on_drop(true)`).

## Rationale

Provides declarative fixture parsing, runtime outcome verification, and end-to-end native execution integration testing for `njc-test-harness` per Week 1 Day 4 deliverables (`GOAL.md` §5, §11, §21) without introducing JS compiler scope creep or placeholder tests for deferred suites.

## Affected files

- Created `crates/test-harness/src/fixture.rs`
- Created `crates/test-harness/tests/native_spike_harness.rs`
- Created `tests/fixtures/README.md`
- Created `tests/fixtures/day3_exit_42.njc-fixture`
- Created `tests/fixtures/day3_arithmetic.njc-fixture`
- Created `tests/fixtures/day3_branching.njc-fixture`
- Created `tests/integration/README.md`
- Created `tests/differential/README.md`
- Created `tests/conformance/README.md`
- Created `tests/stress/README.md`
- Created `.agent-changes/2026-11-30-173317-day4-fixtures-integration/README.md`

## Verification

- `rustfmt --edition 2024 --check crates/test-harness/src/fixture.rs crates/test-harness/tests/native_spike_harness.rs`: passed (exit 0).
- `cargo clippy -p njc-test-harness --all-targets -- -D warnings`: passed (0 warnings).
- `cargo test -p njc-test-harness`: passed (35/35 unit tests including 6/6 `fixture::tests`, 6/6 `native_spike_harness` integration tests).
- `cargo llvm-cov -p njc-test-harness --summary-only`:
  - `crates/test-harness/src/fixture.rs`: **100.00%** lines (395/395, 0 missed), **100.00%** functions (20/20, 0 missed), **100.00%** regions (449/449, 0 missed).

## Outstanding issues

- Differential (`tests/differential/`), Test262 conformance (`tests/conformance/`), and GC/fuzz stress (`tests/stress/`) suites remain intentionally deferred until Week 2+ frontend, IR, and runtime milestones land.
- Edits remain unstaged per swarm coordination rules; `review-agent` will run full workspace verification and commit on `dev`.
