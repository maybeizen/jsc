# Day 7 ELF inspection locale

## Summary

Run native artifact inspection tools with `LC_ALL=C`. Added an artifact
unit test that checks the inspection child's environment.

## Rationale

GNU readelf translated the header used to identify relocatable ELF files.
The inherited locale caused valid objects to fail Week 1 fixture validation.

## Affected files

- `crates/test-harness/src/artifacts.rs`
- `crates/test-harness/tests/unit/artifacts.rs`

## Verification

`LANGUAGE=ru LC_ALL=en_US.UTF-8 cargo test -p njc-test-harness --lib --locked artifacts::tests::inspect_object_and_executable_end_to_end -- --exact`
failed with exit 101 on `76320c0`. The artifact unit tests passed under the
same locale at `a0ccc83`, as did the native exit-42 fixture in both codegen
profiles. A fresh worktree passed `cargo test --workspace --locked`
(82 tests), the release native tests (17 tests), workspace formatting and
Clippy, debug and release builds, and 14 coverage-gate self-tests.
`./scripts/coverage.sh` and `./scripts/coverage.sh --branch` reproduced
986/986 lines, 108/108 functions, 910/910 regions, and 100/100 nightly
branches after stale-profile probes.

## Outstanding issues

GitHub Actions verification of the local correction awaits authorization to
publish it. Day 6 exact-SHA CI remains green.
