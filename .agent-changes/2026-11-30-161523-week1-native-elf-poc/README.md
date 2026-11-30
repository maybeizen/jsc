# Week 1 Native ELF Compilation Proof of Concept (`elf-poc`)

## Summary

Implemented the Week 1 LLVM-to-object-to-ELF native compilation proof of concept as an integration test in `crates/codegen/tests/native_elf_poc.rs`, following ADR 0003 (`docs/adr/0003-llvm-backend-and-elf-linking.md`):

- Initializes the LLVM x86-64 target once via `std::sync::Once` and configures `TargetMachine` with the default Linux x86-64 host triple, baseline CPU `"x86-64"`, features `""`, `RelocMode::PIC`, and `CodeModel::Default`.
- Sets `module.set_triple` and `module.set_data_layout` from the `TargetMachine`, builds `njc_poc_compute(i64, i64) -> i64` (`External` linkage + `noinline` attribute) and `main() -> i32` calling `njc_poc_compute(40, 2)` and libc `printf("%lld\n", ...)`, and verifies the module via `module.verify()` with zero fast-math flags/attributes.
- Exercises both Debug (`OptimizationLevel::None`, no passes) and Release (`OptimizationLevel::Default` + New Pass Manager `default<O2>` with `set_verify_each(true)` and post-pass `module.verify()`).
- Emits ELF64 relocatable objects via `write_to_memory_buffer(&module, FileType::Object)` + `std::fs::write`, links standalone PIE executables via `clang <obj.o> -o <exe>`, verifies `readelf -h`, `nm -n --defined-only`, `ldd`, and clean-environment (`env_clear()`) execution, and asserts RAII temp-directory cleanup on drop.

## Rationale

Validates the end-to-end native compilation pipeline required by `GOAL.md` §3–6 and ADR 0003 before introducing production codegen abstractions or runtime libraries in Week 2+: proves `inkwell 0.11.0` + LLVM 23.1 emits valid x86-64 PIC ELF64 objects that `clang` links into standalone native binaries with zero LLVM or JavaScript engine runtime dependencies.

## Affected files

- Created: `crates/codegen/tests/native_elf_poc.rs`
- Created: `.agent-changes/2026-11-30-161523-week1-native-elf-poc/README.md`

## Verification

- `cargo fmt --all --check`: passed (exit 0).
- `cargo clippy -p njc-codegen --all-targets -- -D warnings`: passed with zero warnings (exit 0).
- `cargo test -p njc-codegen --test native_elf_poc -- --nocapture`: passed (`2 passed; 0 failed; 0 ignored; finished in 0.04s`):
  - `native_elf_poc_debug_unoptimized`: ok
    - `readelf -h poc.o`: `ELF64`, `2's complement, little endian`, `UNIX - System V`, `REL (Relocatable file)`, `Advanced Micro Devices X86-64`
    - `readelf -h poc`: `ELF64`, `2's complement, little endian`, `UNIX - System V`, `DYN (Position-Independent Executable file)`, `Advanced Micro Devices X86-64`
    - `nm -n --defined-only poc`: `0000000000001140 T njc_poc_compute`, `0000000000001150 T main`
    - `ldd poc`: `linux-vdso.so.1`, `libc.so.6 => /usr/lib/libc.so.6`, `/lib64/ld-linux-x86-64.so.2` (zero LLVM/JS-engine references)
    - `env_clear()` execution: exit `0`, stdout `"42\n"`; RAII temp dir removed on drop.
  - `native_elf_poc_release_o2`: ok
    - `readelf -h poc.o`: `ELF64`, `2's complement, little endian`, `UNIX - System V`, `REL (Relocatable file)`, `Advanced Micro Devices X86-64`
    - `readelf -h poc`: `ELF64`, `2's complement, little endian`, `UNIX - System V`, `DYN (Position-Independent Executable file)`, `Advanced Micro Devices X86-64`
    - `nm -n --defined-only poc`: `0000000000001140 T njc_poc_compute`, `0000000000001150 T main`
    - `ldd poc`: `linux-vdso.so.1`, `libc.so.6 => /usr/lib/libc.so.6`, `/lib64/ld-linux-x86-64.so.2` (zero LLVM/JS-engine references)
    - `env_clear()` execution: exit `0`, stdout `"42\n"`; RAII temp dir removed on drop.

## Outstanding issues

None for the Week 1 proof of concept. Production codegen APIs, floating-point IR fast-math tests, and static runtime linking (`libnjc_runtime.a`) are deferred to Week 2+ per the roadmap.
