# Day 6 ELF inspection timeout

## Summary

Gave local ELF inspection tools a 20-second per-command deadline.

## Rationale

Both stable coverage runs on Ubuntu reported a 5-second `nm` timeout in
the native artifact inspection test. The build/test and manual nightly
coverage jobs passed on that revision.

## Affected files

- `crates/test-harness/src/artifacts.rs`
- `docs/progress.md`, `docs/reviews/week-01-acceptance.md`, and
  `docs/research/week-01/day6-coverage-and-ci.md`

## Verification

At `0557d57a77d62cb3b828d7fd817e7a8b13f7531c`, a detached clean worktree
passed formatting, locked builds, workspace-wide Clippy, 81 workspace
tests, 17 release-profile native tests, and 14 gate self-tests. Both
combined coverage gates passed twice, and the unit report reproduced.
Combined production coverage was 985/985 lines, 108/108 functions,
908/908 regions, and 100/100 nightly branches.

## Outstanding issues

On-runner coverage results are tracked in the Week 1 acceptance review.
