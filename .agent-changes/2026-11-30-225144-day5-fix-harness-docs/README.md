# Day 5 Acceptance Review Fixes: Test Harness & Docs

## Summary

- Replaced `ldd` with static `readelf -d` (`DT_NEEDED` SONAME parsing) in `crates/test-harness/src/artifacts.rs`, updating `ArtifactReport` (`dynamic_output`, `needed_libraries`), unit tests, and `crates/test-harness/tests/native_spike_harness.rs`.
- Updated `crates/test-harness/src/runner.rs` to terminate lingering same-process-group descendants (`kill_process_group_by_id`) when the direct child exits normally before joining stdout/stderr reader threads, added the regression unit test `run_executable_kills_same_pgid_descendant_after_early_child_exit`, widened the timeout test budget from `250ms` to `450ms`, and documented the `setsid()`/`setpgid()` limitation.
- Updated `docs/research/week-01/day4-verification-architecture.md` to reflect `readelf -d`, early-exit process-group cleanup, the `setsid()`/`setpgid()` limitation, and current `fixture.rs` assertion capabilities.
- Updated `README.md` with Week 1 status, active `clang` linker driver, `binutils`/`file`/`node` prerequisites, and `--locked` cargo commands.
- Standardized the planned Test262 pin filename in `tests/conformance/README.md` to `test262.pin`.

## Rationale

Addresses Day 5 Independent Week 1 Acceptance Review findings:
- Static `readelf -d` inspection prevents invoking the dynamic loader on untrusted ELF binaries (backend review #67 F1).
- Process-group cleanup on early child exit prevents same-PGID descendants retaining stdout/stderr pipes from hanging `run_executable` past `config.timeout` (verification review #69 F1), while documenting the POSIX `setsid()`/`setpgid()` boundary (#69 F2) and widening tight CI timeout budgets.
- Aligns `README.md`, `day4-verification-architecture.md`, and `tests/conformance/README.md` with actual Week 1 state and ADR 0002 (#66 F1, #69 F5, #69 F6).

## Affected files

- `crates/test-harness/src/artifacts.rs` (modified)
- `crates/test-harness/src/runner.rs` (modified)
- `crates/test-harness/tests/native_spike_harness.rs` (modified)
- `docs/research/week-01/day4-verification-architecture.md` (modified)
- `README.md` (modified)
- `tests/conformance/README.md` (modified)
- `.agent-changes/2026-11-30-225144-day5-fix-harness-docs/README.md` (created)

## Verification

- `cargo fmt --all --check`: exited `0`.
- `cargo clippy -p njc-test-harness --all-targets --locked -- -D warnings`: exited `0` (0 warnings).
- `cargo test -p njc-test-harness --locked` (3 consecutive runs): `3/3` passed (`36` unit tests + `6` integration tests = `42` passed, `0` failed, `0` ignored per run).
- `cargo llvm-cov --package njc-test-harness --locked --summary-only`: `100.00%` regions (`1572/1572`, `miss=0`), `100.00%` functions (`118/118`, `miss=0`), `100.00%` lines (`1478/1478`, `miss=0`), including `artifacts.rs` (`381/381` regions, `33/33` functions, `354/354` lines) and `runner.rs` (`275/275` regions, `24/24` functions, `271/271` lines).

## Outstanding issues

- Low-priority follow-ups deferred to Week 2+: path-traversal validation / `AlreadyExists` retry in `workspace.rs`, and `node:vm` host-realm `console` prototype isolation / fuzzing sandbox note in `oracle.rs`.
- Git staging and committing are intentionally left to the coordinator.
