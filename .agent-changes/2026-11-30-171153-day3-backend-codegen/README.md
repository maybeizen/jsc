# Day 3 Backend Codegen Core (`crates/codegen`)

## Summary

Implemented the core LLVM code generation library surface for `njc-codegen` (`crates/codegen`) against the Day 3 frozen interface contract and ADR 0003:

- Promoted `inkwell.workspace = true` from `[dev-dependencies]` to `[dependencies]` in `crates/codegen/Cargo.toml`.
- Added `crates/codegen/src/error.rs` defining `CodegenError` (10 variants with `Display` and `std::error::Error::source()` implementations for I/O variants).
- Added `crates/codegen/src/target.rs` implementing `OptLevel`, `TargetConfig`, `init_x86_target_once`, `validate_linux_x86_64_triple`, `create_target_machine` (`RelocMode::PIC`, `CodeModel::Default`, baseline `"x86-64"` CPU), and `configure_module`.
- Added `crates/codegen/src/emit.rs` implementing `verify_module`, `run_pass_pipeline` (New Pass Manager with `set_verify_each(true)`), `optimize_module` (`Debug` no-op, `Release` `default<O2>` + re-verify), `emit_object_bytes` (via `write_to_memory_buffer`), `emit_object_file` (with empty/directory path validation), and `compile_module_to_object`, plus a unit test for `LLVMString` to `CodegenError::ObjectEmission` conversion.
- Updated `crates/codegen/src/lib.rs` with crate documentation, module declarations (`emit`, `error`, `linker`, `target`), and public re-exports.

## Rationale

`GOAL.md` §3–6 and ADR 0003 require a reusable, strictly verified Linux x86-64 LLVM codegen backend emitting PIC ELF64 relocatable object files without fast-math flags, without `unsafe` blocks, and with 100.00% line/function/region test coverage. Extracting `object_emission_error(LLVMString)` and chaining `Result::and_then` in `emit.rs` preserves the exact public API while avoiding unreachable error-propagation regions on guaranteed-valid x86-64 ELF paths.

## Affected files

- Modified: `crates/codegen/Cargo.toml`
- Modified: `crates/codegen/src/lib.rs`
- Created: `crates/codegen/src/error.rs`
- Created: `crates/codegen/src/target.rs`
- Created: `crates/codegen/src/emit.rs`
- Created: `.agent-changes/2026-11-30-171153-day3-backend-codegen/README.md`

## Verification

- `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed (0 warnings, 0 `unsafe` blocks).
- `RUSTDOCFLAGS="-D warnings" cargo doc -p njc-codegen --no-deps`: passed (0 warnings).
- `cargo test --workspace`: passed (24/24 tests: 3 CLI, 6 `njc-codegen` unit tests, 9 `native_compilation_spike`, 2 `native_elf_poc`, 2 `njc-codegen` `toolchain_compat`, 2 `njc-frontend` `toolchain_compat`).
- `cargo build --workspace --release`: passed.
- `scripts/coverage.sh` (`cargo llvm-cov --workspace --all-targets --summary-only`): **100.00%** regions (265/265), **100.00%** functions (36/36), **100.00%** lines (262/262) across all workspace source files (`cli/src/main.rs`, `codegen/src/emit.rs`, `codegen/src/error.rs`, `codegen/src/linker.rs`, `codegen/src/target.rs`).

## Outstanding issues

None. Changes remain unstaged in the shared workspace for coordinated commits.
