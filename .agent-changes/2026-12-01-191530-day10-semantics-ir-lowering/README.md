# Day 10 semantic analysis, NativeJS IR, and AST-to-IR lowering

## Summary

Implemented the Week 2 Day 10 semantic analysis, intermediate representation,
verifier, and AST-to-IR lowering pipeline:
- `njc-semantics`: lifetime-free `SemanticProgram`, `SemanticStmt`, `SemanticExpr`,
  `SemanticType::{Number, Undefined}`, `HostBinding::ConsoleLog`, and `analyze`.
- `njc-ir`: Oxc/LLVM-independent `ValueId`, `BlockId`, `ValueCategory`,
  `BinaryArithOp`, `HostOp`, `Instruction`, `Terminator`, `IrFunction`,
  `IrProgram`, `verify_program`, and deterministic `format_program`.
- `njc-lowering`: `lower_program` preserving strict left-to-right evaluation
  order and source spans without constant folding, verified via `verify_program`.
- Added Week 2 research note `docs/research/week-02/day10-semantics-and-ir.md`
  and updated `docs/progress.md` and `docs/compatibility.md`.

## Rationale

Week 2 Day 10 requires a compiler-owned semantic and IR layer between the
Day 9 Oxc frontend and future Day 11+ LLVM lowering, preserving ECMAScript
Number semantics, left-to-right evaluation order, and explicit IR invariants.

## Affected files

- `crates/ir/Cargo.toml`
- `crates/ir/src/{lib,ir,verify,format}.rs`
- `crates/ir/tests/unit/{ir,verify,format}.rs`
- `crates/semantics/Cargo.toml`
- `crates/semantics/src/{lib,model,analyzer}.rs`
- `crates/semantics/tests/unit/{model,analyzer}.rs`
- `crates/lowering/Cargo.toml`
- `crates/lowering/src/lib.rs`
- `crates/lowering/tests/unit/lowering.rs`
- `crates/lowering/tests/frontend_to_ir.rs`
- `docs/research/week-02/day10-semantics-and-ir.md`
- `docs/progress.md`
- `docs/compatibility.md`

## Verification

- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
- `cargo build --workspace --locked` and `cargo build --workspace --release --locked`: pass
- `cargo test --workspace --locked`: 169 passed, 0 failed, 0 ignored (+ 2 doc-tests)
- `cargo test --workspace --release --locked -p njc-codegen -p njc-test-harness -p njc-frontend -p njc-semantics -p njc-ir -p njc-lowering`: pass
- `./scripts/test-coverage-gate.sh`: 20/20 self-tests pass
- `./scripts/coverage.sh`: 2665/2665 lines, 274/274 functions, 2523/2523 regions (miss=0 across 26 files)
- `./scripts/coverage.sh --branch` (`nightly-2026-11-25`): 2665/2665 lines, 274/274 functions, 2523/2523 regions, 344/344 branches (miss=0)

## Outstanding issues

- LLVM lowering of `IrProgram` (`Number::exponentiate` helper, `console.log`
  runtime emission) and CLI integration are deferred to Day 11+ as scoped.
