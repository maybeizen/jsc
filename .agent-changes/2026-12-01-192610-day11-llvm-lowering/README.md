# Day 11: Production NativeJS IR -> LLVM IR Lowering (`njc-codegen`)

## Summary

- Added `CodegenError::IrVerification { details: String }` to `crates/codegen/src/error.rs` with `Display` formatting and `Error::source() -> None`.
- Updated `crates/codegen/tests/unit/error.rs` to cover `IrVerification` and `InvalidRuntimeArchive`, restoring 100% coverage for `error.rs`.
- Implemented zero-`unsafe` production NativeJS IR (`njc-ir`) to LLVM IR lowering in `crates/codegen/src/lower.rs` and re-exported `lower_ir_to_module` from `crates/codegen/src/lib.rs`:
  - Verifies every input `IrProgram` via `njc_ir::verify_program` before lowering, returning `CodegenError::IrVerification` on failure.
  - Configures the `njc_program` LLVM module via `configure_module`.
  - Declares external ABI marker `@njc_rt_abi_v1` (unread) and `nounwind` runtime symbols `@njc_rt_init`, `@njc_rt_console_log`, and `@njc_rt_number_exp` from `njc_runtime_abi`.
  - Defines `nounwind` `main() -> i32`, calls `njc_rt_init(RUNTIME_ABI_VERSION)`, checks completion status (`== COMPLETION_NORMAL`), lowers `NumberConst` bit-exact via `i64 -> double` bitcast, lowers all six `BinaryArithOp`s (`fadd`, `fsub`, `fmul`, `fdiv`, `frem`, and `@njc_rt_number_exp`) with zero fast-math flags, lowers `HostCall::ConsoleLog` (0-arg null pointer and N-arg stack-allocated `[N x { i64, i64 }]` via safe `insertvalue`/`store`, supporting both `Number` and `Dynamic` arguments, completion status checks, and `TAG_UNDEFINED` result binding), and verifies the module via `verify_module`.
- Added unit tests in `crates/codegen/tests/unit/lower.rs` and added `njc-diagnostics` under `[dev-dependencies]` in `crates/codegen/Cargo.toml` (with `Cargo.lock` updated) so unit tests can construct `IrProgram` with `SourceId`.

## Rationale

Provides the production `njc-ir` -> LLVM IR lowering backend for Week 2 Day 11 under ADRs 0003, 0004, and 0005, guaranteeing strict IEEE-754 floating-point semantics (zero fast-math flags, bit-exact special float constants, spec-compliant `**` via `njc_rt_number_exp`) and explicit completion status propagation with zero `unsafe` code.

## Affected files

- `crates/codegen/Cargo.toml` (modified: added `njc-diagnostics` dev-dependency)
- `Cargo.lock` (modified: recorded `njc-diagnostics` dev-dependency for `njc-codegen`)
- `crates/codegen/src/error.rs` (modified: added `CodegenError::IrVerification`)
- `crates/codegen/src/lib.rs` (modified: exported `lower` module and `lower_ir_to_module`)
- `crates/codegen/src/lower.rs` (created: production IR -> LLVM IR lowering)
- `crates/codegen/tests/unit/error.rs` (modified: added `IrVerification` and `InvalidRuntimeArchive` cases)
- `crates/codegen/tests/unit/lower.rs` (created: unit tests for IR lowering, verification rejection, special floats, all binary ops, `console.log` variants, and Debug/Release fast-math checks)

## Verification

- `cargo fmt --all --check`: passed (exit 0).
- `cargo clippy -p njc-codegen --all-targets --locked -- -D warnings`: passed with 0 warnings (exit 0).
- `cargo test -p njc-codegen --locked`: all 31 tests passed (18 unit tests + 9 `native_compilation_spike` + 2 `native_elf_poc` + 2 `toolchain_compat`; 0 failed).
- `cargo +nightly-2026-11-25 llvm-cov -p njc-codegen --lib --branch --json --summary-only`:
  - `crates/codegen/src/lower.rs`: **100.0%** lines (`230/230`), **100.0%** functions (`4/4`), **100.0%** regions (`196/196`), **100.0%** branches (`6/6`).
  - `crates/codegen/src/error.rs`: **100.0%** lines (`32/32`), **100.0%** functions (`2/2`), **100.0%** regions (`52/52`), `0/0` branches.

## Outstanding issues

- Current lowering handles single-block `bb0` programs with `NumberConst`, `NumberBinary`, `HostCall::ConsoleLog`, and `Terminator::ReturnNormal` as defined in Week 2 Day 10/11 `njc-ir`. Multi-block CFGs, additional value categories, and additional runtime helpers will extend `lower.rs` in subsequent milestones.
