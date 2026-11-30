# Differential Tests (`tests/differential/`)

## Responsibility

Executes supported strict-mode JavaScript programs in both NativeJS (`njc`) native executables and the pinned Node.js reference oracle (`njc_test_harness::oracle::NodeOracle`), comparing normalized observable outcomes (exit code, stdout, stderr) across `Debug` and `Release` builds.

## Naming Conventions

- Strict-mode fixtures named `<category>_<scenario>.njc-fixture` with `oracle = node` and deterministic inputs (no wall-clock timestamps, randomness, or host-specific stack traces).

## Current Status

- **Deferred until language/runtime milestones land (Week 3+):** The Node.js oracle plumbing (`njc_test_harness::oracle`) is implemented and unit-tested in Week 1 Day 4, but no JavaScript differential fixtures exist yet because the JS frontend, IR, and runtime are not yet implemented. Do not add placeholder or fake differential tests.
