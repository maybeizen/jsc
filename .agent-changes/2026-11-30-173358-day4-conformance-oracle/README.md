# Day 4: Node.js Differential Oracle Adapter and Verification Architecture Research

## Summary

- Implemented `crates/test-harness/src/oracle.rs` with zero new external dependencies, zero `unsafe` blocks, full rustdoc, and 100.00% line/function/region coverage:
  - `NodeVersion` (`major`, `minor`, `patch`) with `Display` (`v{major}.{minor}.{patch}`) and `parse_node_version`.
  - `OracleResult` (`termination`, `stdout`, `stderr`) and `NodeOracle` (`binary`, `expected_version`, `timeout`).
  - `NodeOracle::system_default`, `NodeOracle::verify_version` (checks `node --version` with `EnvMode::Inherit`, returning `ToolFailed`, `InvalidOracleVersion`, or `OracleVersionMismatch` on failure), and `NodeOracle::run_strict_script` (executes scripts in a clean `node:vm` `vm.runInNewContext` `Script` sandbox via `node -e <wrapper> -- <script>` with `NO_COLOR=1`, deterministic `String(v)` `console.log`, and zero shell interpolation).
  - Added 6 unit tests covering valid/malformed version parsing, host Node version verification and pin mismatch, missing binary (`SpawnFailed`), non-zero/signaled `--version` (`ToolFailed`), invalid version output, `Script`-goal sandbox isolation (`this === globalThis`, no `module`/`require`/`process`, `-0` -> `0`), thrown runtime errors, top-level `return` `SyntaxError`, and timeout enforcement.
- Authored `docs/research/week-01/day4-verification-architecture.md` documenting the five-layer compiler verification pyramid, non-shell subprocess execution and process-group timeout cleanup, fixture conventions and Week 2+ JS compiler integration path, Node.js `v26.13.1` `vm.runInNewContext` oracle boundaries, Test262 reproducible shallow-clone/pinned-SHA acquisition and 5-bucket classification, and the deferred Week 2+ property-based testing (`proptest`), fuzzing (`cargo-fuzz`), and mutation testing (`cargo-mutants`) roadmap.

## Rationale

- `GOAL.md` §2, §7, §11, and `ADR 0002` require a pinned Node.js differential oracle (`v26.13.1`) used strictly as a testing dependency (never embedded in generated executables) and executing under true ECMAScript `Script` semantics rather than CommonJS wrappers.
- `GOAL.md` §19.2 and §21 require documented verification architecture and exact 100.00% raw line, function, and region coverage on first-party test harness code itself.

## Affected files

- Created `crates/test-harness/src/oracle.rs`
- Created `docs/research/week-01/day4-verification-architecture.md`
- Created `.agent-changes/2026-11-30-173358-day4-conformance-oracle/README.md`

## Verification

- `rustfmt --edition 2024 --check crates/test-harness/src/oracle.rs`: pass
- `cargo clippy -p njc-test-harness --all-targets -- -D warnings`: pass (0 warnings)
- `cargo test -p njc-test-harness` (5 consecutive runs, eliminating temp-executable `ETXTBSY` race via `check_version_outcome`): 5/5 pass (35/35 unit tests incl. 6/6 `oracle::tests::*`, 6/6 integration tests)
- `./scripts/coverage.sh --unit`: pass
- `./scripts/coverage.sh`: pass (`COVERAGE GATE PASSED`, 0 missed across all 11 production files):
  - `oracle.rs`: **184/184 regions (100.00%, 0 missed)**, **12/12 functions (100.00%, 0 missed)**, **216/216 lines (100.00%, 0 missed)**, branches `0/0 -` (unavailable on stable `1.100.1`).
  - Workspace total: **1667/1667 lines, 148/148 functions, 1766/1766 regions (miss=0)**.

## Outstanding issues

- Differential compiler tests comparing `njc`-compiled native executables against `NodeOracle` are intentionally not claimed or run yet; JavaScript frontend/lowering/runtime implementation begins in Week 2+.
- Branch coverage remains unavailable on pinned stable Rust `1.100.1` (`-Z coverage-options=branch` requires nightly).
- Test262 runner implementation, `proptest`, `cargo-fuzz`, and `cargo-mutants` remain deferred to Week 2+ / Week 15 per the roadmap.
