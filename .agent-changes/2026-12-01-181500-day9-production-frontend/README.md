# Day 9 production JavaScript frontend and diagnostics

## Summary

Implemented `njc-diagnostics` (`SourceId`, `Span`, `LineColumn`, `SourceFile`,
`SourceMap`, `Diagnostic`, `DiagnosticCategory`, `DiagnosticCode`,
`sort_diagnostics`, and deterministic color-free rendering) and `njc-frontend`
(Oxc `0.160.0` `SourceType::script()` integration, `ADR 0002` `"use strict";`
directive enforcement, strict-mode early-error validation, and Week 2 syntax
subset classification). Added Week 2 research notes, differential parsing tests
against pinned Node.js `v26.13.1`, and updated `docs/progress.md` and
`docs/compatibility.md`.

## Rationale

Week 2 Day 9 requires a production frontend and source/diagnostic
infrastructure that safely wraps Oxc's arena-allocated AST, enforces
strict-script policy and strict-mode early errors not checked by `oxc_parser`,
and classifies unsupported valid ECMAScript separately from syntax errors.

## Affected files

- `Cargo.toml`
- `crates/diagnostics/src/{lib,source,diagnostic,render}.rs`
- `crates/diagnostics/tests/unit/{source,diagnostic,render}.rs`
- `crates/frontend/Cargo.toml`
- `crates/frontend/src/{lib,parser,strict,subset}.rs`
- `crates/frontend/tests/unit/{lib,parser,strict,subset}.rs`
- `crates/frontend/tests/{frontend_acceptance,differential_parse}.rs`
- `docs/research/week-02/day9-frontend-and-oxc.md`
- `docs/progress.md`
- `docs/compatibility.md`

## Verification

- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
- `cargo build --workspace --locked` and `cargo build --workspace --release --locked`: pass
- `cargo test --workspace --locked`: 132 passed, 0 failed, 0 ignored (plus 1 doc-test)
- `cargo test --workspace --release --locked -p njc-codegen -p njc-test-harness`: pass (Day 8 native/ABI regression)
- `./scripts/test-coverage-gate.sh`: 20/20 self-tests pass
- `./scripts/coverage.sh`: 2096/2096 lines, 229/229 functions, 1982/1982 regions (miss=0 across 20 files)
- `./scripts/coverage.sh --unit`: 2055/2096 lines, 221/229 functions, 1941/1982 regions
- `./scripts/coverage.sh --branch` (`nightly-2026-11-25`): 2096/2096 lines, 229/229 functions, 1982/1982 regions, 266/266 branches (miss=0)

## Outstanding issues

- Semantic analysis (scope/binding resolution), IR lowering, and native
  execution of the parsed Week 2 target (`console.log(20 + 22);`) are deferred to
  Day 10+ as scoped.
- Caret alignment in `njc-diagnostics` counts Unicode scalar values (`char`s)
  and treats tabs as 1 column; terminal display width / tab stops are not
  modeled.
