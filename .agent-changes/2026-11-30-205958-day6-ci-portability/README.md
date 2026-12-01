# Day 6 Ubuntu process-group cleanup

## Summary

Passed `--` before the negative process-group operand to the external
`kill` command. The timeout and early-exit tests now check wall-clock
completion and accept a terminated descendant pending reaping.

## Rationale

The GitHub Actions Ubuntu runner reproduced an early-exit case where a
descendant held the stdout pipe open for 30 seconds. The local `kill`
implementation had accepted the original argument list.

## Affected files

- `crates/test-harness/src/runner.rs`
- `crates/test-harness/tests/unit/runner.rs`
- `docs/reviews/week-01-acceptance.md`, `docs/progress.md`, and
  `docs/research/week-01/day6-coverage-and-ci.md`

## Verification

The corrected checkout at `5bc0b7ba7b731e5fe50b2312da3a7bb337b6107b` passed
81 workspace tests, 17 release-profile native tests, and 14 coverage-gate
self-tests. Coverage passed on stable and nightly, including repeat runs
with planted stale profile files. Nightly measured 100/100 branches.

## Outstanding issues

The harness documents descendants leaving the parent process group as a
limitation. GitHub Actions evidence is recorded in the Week 1 review.
