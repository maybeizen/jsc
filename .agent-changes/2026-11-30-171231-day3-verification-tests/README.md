# Day 3 Native Compilation Spike & Codegen Verification Suite

## Summary

Authored the Day 3 integration test suite in `crates/codegen/tests/native_compilation_spike.rs` exercising the full `njc_codegen` public API (`OptLevel`, `TargetConfig`, `CodegenError`, `init_x86_target_once`, `validate_linux_x86_64_triple`, `create_target_machine`, `configure_module`, `verify_module`, `optimize_module`, `run_pass_pipeline`, `emit_object_bytes`, `emit_object_file`, `compile_module_to_object`, `LinkConfig`, and `link_executable`) across both `OptLevel::Debug` and `OptLevel::Release` profiles:

1. **Initial exit-42 program (`Debug` & `Release`):** Builds `add i32 20, 22`, emits ELF64 `.o`, links via `clang`, verifies artifacts with `file`, `readelf -h`, `nm -n --defined-only`, `objdump -d`, and `ldd` (asserting ELF64 x86-64, `T main`, and zero LLVM/JS-engine dynamic dependencies), and executes in `Command::env_clear()` asserting exit status `42`.
2. **Arithmetic experiment (`Debug` & `Release`):** Exercises `mul`, `sub`, `sdiv`, `srem`, and `add` (`((10 * 7) - 14) / 2 + (17 % 5) = 30`), asserting identical exit status across `Debug` and `Release`.
3. **Function definition & invocation (`Debug` & `Release`):** Defines `njc_spike_calc(i32, i32, i32) -> i32` (`External` linkage + `noinline`) called from `main`, verifying `T njc_spike_calc` in `nm`, `<njc_spike_calc>:` in `objdump -d`, and identical exit status `47` across `Debug` and `Release`.
4. **Conditional branching (`Debug` & `Release`):** Defines `njc_spike_choose(i32) -> i32` (`icmp sgt` + `br i1` + `then`/`else`/`merge` `phi`) called twice from `main` to exercise both true and false paths, verifying `T njc_spike_choose`, `<njc_spike_choose>:`, and identical exit status `36` across `Debug` and `Release`.
5. **Reproducible object emission:** Verifies repeated compilations of identical LLVM modules emit byte-for-byte identical ELF64 object buffers under both `Debug` and `Release`.
6. **Failure-path, diagnostic, and stale-output coverage:** Exercises `UnsupportedTargetTriple`, `TargetLookup`, `ModuleVerification` (ensuring no `.o` is written on failure), `PassExecution`, `InvalidOutputPath` (empty path & directory path for both `emit_object_file` and `link_executable`), `OutputWrite`, `EmptyObjectList`, `LinkerSpawn`, `LinkerFailed` (asserting non-empty `stderr`, exit status, and removal of a pre-existing stale output binary), and `Display`/`Debug`/`std::error::Error::source()` across every `CodegenError` variant.

## Rationale

Satisfies Day 3 (Week 1) native compilation verification requirements (`GOAL.md` §11, §21; `ADR-0003`) by independently validating native ELF64 code generation, linking, clean-environment execution, reproducible `.o` emission, and error/stale-output handling across Debug and Release profiles while enforcing 100.00% line, function, and region coverage across workspace production code.

## Affected files

- Created: `crates/codegen/tests/native_compilation_spike.rs`
- Created: `.agent-changes/2026-11-30-171231-day3-verification-tests/README.md`

## Verification

All workspace quality, build, test, and coverage gates were executed and passed:

- `cargo fmt --all --check`: **pass** (exit 0)
- `cargo clippy --workspace --all-targets -- -D warnings`: **pass** (exit 0, 0 warnings)
- `cargo test --workspace`: **24/24 passed** (3 `njc-cli` integration, 6 `njc-codegen` unit, 9 `native_compilation_spike`, 2 `native_elf_poc`, 2 `njc-codegen` `toolchain_compat`, 2 `njc-frontend` `toolchain_compat`)
- `cargo build --workspace --release`: **pass** (exit 0)
- `scripts/coverage.sh` (`cargo llvm-cov --workspace --all-targets --summary-only`): **100.00%** across all production source files:
  - `cli/src/main.rs`: 3/3 regions (100.00%), 1/1 functions (100.00%), 3/3 lines (100.00%)
  - `codegen/src/emit.rs`: 79/79 regions (100.00%), 16/16 functions (100.00%), 92/92 lines (100.00%)
  - `codegen/src/error.rs`: 45/45 regions (100.00%), 2/2 functions (100.00%), 30/30 lines (100.00%)
  - `codegen/src/linker.rs`: 87/87 regions (100.00%), 8/8 functions (100.00%), 77/77 lines (100.00%)
  - `codegen/src/target.rs`: 51/51 regions (100.00%), 9/9 functions (100.00%), 60/60 lines (100.00%)
  - **TOTAL:** 265/265 regions (**100.00%**), 36/36 functions (**100.00%**), 262/262 lines (**100.00%**)

## Outstanding issues

- On LLVM 23.1 x86-64, `LLVMTargetMachineEmitToMemoryBuffer` does not return `Err` for invalid module-level inline assembly (it prints diagnostics to stderr and returns `Ok`) and crashes inside LLVM on unsupported x86-64 object formats (`x86_64-unknown-unknown-wasm`/`xcoff`); `CodegenError::ObjectEmission` mapping is therefore unit-tested directly in `crates/codegen/src/emit.rs` with a real `LLVMString` while its `Display`/`Error::source` behavior is verified in `native_compilation_spike.rs`.
- Branch coverage remains unmeasured on the stable Rust toolchain (`cargo-llvm-cov` requires nightly for branch instrumentation), as documented in `scripts/coverage.sh`.
