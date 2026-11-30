# Stress & Fuzz Tests (`tests/stress/`)

## Responsibility

Long-running and adversarial verification suites: garbage-collector stress tests (collect-on-every-allocation, deep object graphs, unreachable cycles, suspended async frames), sanitizer/Miri checks, and minimized fuzzing regression corpora for the parser adapter, lowering, and IR verifier.

## Naming Conventions

- Regression cases named `<subsystem>_<issue-or-hash>.js` or `.njc-fixture`, grouped under `gc/`, `fuzz/`, and `async/`.

## Current Status

- **Deferred until managed heap, GC, and parser/IR milestones land (Week 9+ for GC stress; Week 2+ for parser/IR fuzzing):** No runtime heap or parser lowering exists in Week 1. Do not add synthetic placeholder stress tests.
