# Day 8 native runtime coverage

## Summary

- Isolated stable and nightly coverage build roots and cleared retained native
  ELF coverage maps before each measurement.
- Removed stale JSON and LCOV exports for the active mode before invoking Cargo.
- Extended production source discovery to recognize raw function names and
  nested generic bounds and omit declarations and file-level test-only code.

## Rationale

Coverage from a statically linked Rust runtime requires both the generated ELF
mapping and the child process profile. A failed run must not leave older
exports that could be mistaken for its results.

## Affected files

- `scripts/coverage.sh`
- `scripts/test-coverage-gate.sh`

## Verification

`bash -n scripts/coverage.sh scripts/test-coverage-gate.sh`,
`./scripts/test-coverage-gate.sh` (20/20 checks), and `git diff --check` passed.
An isolated workspace whose runtime function ran only through a native PIE
reported 3/3 lines, 1/1 functions, and 5/5 regions with Rust 1.100.1 and
nightly-2026-11-25. Nightly reported 2/2 branches. Both toolchains emitted
separate profiles for two child processes. Repeat runs removed planted stale
profile and executable files and produced byte-identical JSON summaries.

## Outstanding issues

The source-discovery scanner uses bounded syntax checks. The isolated probe
verifies toolchain compatibility and subprocess profile collection. Integrated
workspace results belong in the Day 8 verification report.
