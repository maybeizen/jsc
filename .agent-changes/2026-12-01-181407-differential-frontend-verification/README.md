# Differential Frontend Verification & Coverage Gate

## Summary

Added `crates/frontend/tests/differential_parse.rs` to perform parse-only differential verification between `njc-frontend` (`parse_and_validate` / `classify_diagnostics`) and the pinned Node.js `v26.13.1` (`node:vm` `new vm.Script(...)`) oracle, and verified all workspace clippy, formatting, and coverage gates.

## Rationale

Ensures `njc-frontend` agrees with ECMAScript `Script`-goal parsing and strict-mode early errors against the pinned `.nvmrc` Node.js oracle without executing arbitrary JavaScript, while verifying that valid non-strict or outside-Week-2-subset scripts are classified as `StrictPolicy` / `UnsupportedSyntax` rather than `SyntaxError`.

## Affected files

- Created: `crates/frontend/tests/differential_parse.rs`

## Verification

- `cargo test -p njc-frontend --test differential_parse --locked`: 4 passed, 0 failed, 0 ignored.
- `cargo clippy -p njc-frontend --all-targets --locked -- -D warnings`: passed (exit 0).
- `cargo fmt --all --check`: passed (exit 0).
- `./scripts/test-coverage-gate.sh`: all 20 coverage-gate self-tests passed.
- `./scripts/coverage.sh`: 20 test suites, 132 passed, 0 failed; workspace raw counts: 2096/2096 lines (miss=0), 229/229 functions (miss=0), 1982/1982 regions (miss=0) across 20 production files.
- `./scripts/coverage.sh --unit`: 11 test suites, 91 passed, 0 failed; workspace unit-only counts: 2055/2096 lines (miss=41), 221/229 functions (miss=8), 1941/1982 regions (miss=41).
- `./scripts/coverage.sh --branch`: 20 test suites, 132 passed, 0 failed; workspace raw counts: 2096/2096 lines (miss=0), 229/229 functions (miss=0), 1982/1982 regions (miss=0), 266/266 branches (miss=0).

## Outstanding issues

None.
