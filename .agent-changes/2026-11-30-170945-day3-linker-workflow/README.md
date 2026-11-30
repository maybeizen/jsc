# Day 3 Linker Workflow (`crates/codegen/src/linker.rs`)

## Summary

Implemented the native ELF linking module `crates/codegen/src/linker.rs` against the frozen Day 3 `njc-codegen` shared interface contract:

- Added `LinkConfig` (`Debug`, `Clone`, `PartialEq`, `Eq`) with `linker`, `object_paths`, and `output_path` fields plus `LinkConfig::with_clang(object_paths, output_path)` defaulting to `"clang"`.
- Added `link_executable(&LinkConfig) -> Result<(), CodegenError>` which validates non-empty `object_paths`, non-empty `output_path`, and non-directory `output_path`, invokes the linker driver directly via `std::process::Command` (never through a shell) with `<object_paths...> -o <output_path>`, returns `CodegenError::LinkerSpawn` on launch failure, and on non-zero exit removes any stale file at `output_path` before returning `CodegenError::LinkerFailed` with exit status and captured stderr.
- Added unit tests in `crates/codegen/src/linker.rs` covering `LinkConfig::with_clang`, derived traits, empty object list, empty output path, directory output path, and linker spawn failure.

## Rationale

`GOAL.md` §6 and `docs/adr/0003-llvm-backend-and-elf-linking.md` §5 require `njc-codegen` to link native relocatable ELF64 object files into standalone Linux x86-64 PIE executables via `clang` invoked directly (without a shell), surface structured diagnostics with captured stderr on linker errors, and ensure a failed link never leaves a stale binary at the destination path.

## Affected files

- Created: `crates/codegen/src/linker.rs`
- Created: `.agent-changes/2026-11-30-170945-day3-linker-workflow/README.md`

## Verification

- `rustfmt --edition 2024 --check crates/codegen/src/linker.rs`: passed (exit 0).
- `cargo clippy -p njc-codegen --lib -- -D warnings`: passed (0 warnings, 0 `unsafe` blocks).
- `cargo test -p njc-codegen --lib`: 5 passed, 0 failed (`linker::tests::*`).
- `cargo llvm-cov -p njc-codegen --summary-only -- --skip emit_and_pass_failure_paths`:
  - `linker.rs`: **100.00%** regions (87/87), **100.00%** functions (8/8), **100.00%** lines (77/77).
  - Integration tests exercising `link_executable` (`linker_failure_paths_and_stale_output_removal`, `exit_42_program_debug_and_release`, `arithmetic_experiment_debug_and_release`, `function_definition_and_invocation_debug_and_release`, `conditional_branching_debug_and_release`) all passed.

## Outstanding issues

- None in `crates/codegen/src/linker.rs`.
- Unrelated to `linker.rs`: during verification, `emit_and_pass_failure_paths` in `crates/codegen/tests/native_compilation_spike.rs` (owned by `verification-agent` / `backend-agent`) failed because invalid inline assembly emitted an object buffer instead of returning `Err(CodegenError::ObjectEmission)`.
- Static runtime archive linking (`libnjc_runtime.a` and platform libs per ADR 0003 §5) is deferred to Week 2+ when `crates/runtime` is introduced.
