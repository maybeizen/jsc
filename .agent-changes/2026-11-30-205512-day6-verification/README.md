# Day 6 compiler and coverage verification

## Summary

Validated Script-goal parser behavior, tightened Linux x86-64 target
validation, and checked temporary workspace labels and retries. Moved
private unit test modules into test-only source files. Added a pinned
nightly branch gate, hardened CI, and documented Week 1 evidence.

## Rationale

Resolve the Week 1 audit findings and measure all executable production
source against raw LLVM coverage counts. Keep stable Rust for regular
builds and isolate nightly instrumentation.

## Affected files

- `GOAL.md`, `crates/frontend/tests/`, `crates/codegen/{src,tests}/`,
  and `crates/test-harness/{src,tests}/`.
- `.nvmrc`, `.github/workflows/ci.yml`, `scripts/coverage.sh`,
  `scripts/coverage-nightly.pin`, and `scripts/test-coverage-gate.sh`.
- `docs/testing.md`, `docs/progress.md`,
  `docs/reviews/week-01-acceptance.md`, and
  `docs/research/week-01/day6-coverage-and-ci.md`.

## Verification

Detached worktree at `7b4d91841009ad5e1d9466ab355469d69a020718` passed locked
dependency resolution, formatting, Clippy, debug and release builds, 81
workspace tests, 17 release-profile native tests, 14 gate self-tests, and
actionlint 1.7.12. Stable and nightly combined counts agreed at 984/984
lines, 108/108 functions, and 906/906 regions. Nightly covered 100/100
branches. Repeated runs removed planted invalid profiles and produced
byte-identical JSON summaries.

## Outstanding issues

The nightly job requires manual dispatch during Week 1. The Week 2 ABI
spike still needs to verify the generated-frame panic path and instrumented
runtime archive linkage. See the Day 6 acceptance record for CI results.
