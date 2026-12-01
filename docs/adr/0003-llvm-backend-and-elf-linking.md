# ADR 0003: LLVM backend code generation and ELF linking

- **Status:** Accepted (provisional elements: runtime static-library linkage details until the Week 2 linking spike)
- **Date:** 2026-11-30
- **Owner:** maintainer (backend/codegen has a single owner per GOAL.md §19.3)

## Context

`GOAL.md` §3–6 requires `njc` to lower JavaScript through a custom IR to LLVM
IR, verify the LLVM module, emit native Linux x86-64 ELF object files, and link
them with a native linker (initially `clang` as linker driver) into standalone
native executables that run without a JavaScript engine or LLVM installed.
`GOAL.md` §7.1 and §9 additionally require strict IEEE-754 binary64 semantics
without LLVM fast-math flags, and `GOAL.md` §11 requires native verification
(ELF headers, symbols, shared library dependencies, and clean-environment
execution).

ADR 0001 pinned `inkwell =0.11.0` (`llvm23-1-prefer-dynamic`, `target-x86`) and
system LLVM/`clang` 23.1.x. Local host measurements and `inkwell 0.11.0` API
verification are recorded in
[`docs/research/week-01/llvm-object-and-elf.md`](../research/week-01/llvm-object-and-elf.md).

## Alternatives

1. **PIC object emission (`RelocMode::PIC`) + `clang` default PIE linking (chosen).**
   Matches Linux x86-64 distro defaults (`clang` links PIE by default), works
   cleanly with both GNU `ld` and `lld` with zero text-relocation warnings, and
   avoids `-no-pie` workarounds.
2. **Static relocations (`RelocMode::Static`) + `clang -no-pie` (`ET_EXEC`).**
   Produces warnings (`DT_TEXTREL`) or link failures under default PIE linking
   and disables ASLR on generated executables. Rejected.
3. **Require `-fuse-ld=lld` unconditionally.**
   Faster links on large binaries, but `lld` is packaged separately from `clang`
   on some Linux distributions and CI images. Better offered as an optional
   override rather than a hard Week 1 requirement.
4. **Invoke `ld` directly instead of `clang`.**
   Requires locating distro-specific CRT objects (`Scrt1.o`, `crti.o`,
   `crtbeginS.o`, `crtendS.o`, `crtn.o`) and libc/libgcc search paths manually.
   Fragile across distros; rejected in favor of `clang` as linker driver.
5. **Legacy LLVM `PassManagerBuilder` for IR optimization.**
   Removed in LLVM 17+ (`#[llvm_versions(..=16)]` in `inkwell 0.11.0`); unavailable
   on LLVM 23.1. Must use the New Pass Manager (`Module::run_passes`).

## Decision

### 1. Target and `TargetMachine` Configuration

All code generation in `crates/codegen` targets Linux x86-64 SysV AMD64 ABI:

- **Initialization:** Call `Target::initialize_x86(&InitializationConfig::default())`
  once (guarded by `std::sync::Once`).
- **Triple:** Use `TargetMachine::get_default_triple()` verified to begin with
  `x86_64` and target Linux ELF (or explicit `TargetTriple::create("x86_64-pc-linux-gnu")`
  when deterministic target specification is needed).
- **CPU & features:** Baseline CPU `"x86-64"`, feature string `""` (portable
  x86-64-v1 SSE2 baseline; no host-specific AVX/AVX-512 assumptions).
- **Relocation & code model:** `RelocMode::PIC`, `CodeModel::Default`.
- **Optimization profiles:**
  - Debug / default (`njc build`): `OptimizationLevel::None`; do not run LLVM
    IR optimization passes.
  - Release (`njc build --release`): `OptimizationLevel::Default` (`-O2`), and
    run LLVM's New Pass Manager pipeline `"default<O2>"` via
    `module.run_passes("default<O2>", &target_machine, PassBuilderOptions::create())`.

### 2. Module Configuration and Verification Gate

Before running optimization passes or emitting object code, `crates/codegen`
MUST:

1. Set the module target triple: `module.set_triple(&triple)`.
2. Set the module data layout from the target machine:
   ```rust
   let target_data = target_machine.get_target_data();
   module.set_data_layout(&target_data.get_data_layout());
   ```
3. Verify the LLVM module with `module.verify()`. Verification failure MUST
   return a structured codegen error and MUST NOT emit an object file or invoke
   the linker. When IR optimization passes run in release mode, verify both
   before and after `run_passes` (or enable `pass_opts.set_verify_each(true)` in
   tests/debug).

### 3. Strict IEEE-754 Floating-Point Contract

To preserve ECMAScript `Number` (IEEE-754 binary64) semantics (`GOAL.md` §7.1, §9):

- `crates/codegen` MUST NEVER call `InstructionValue::set_fast_math_flags` or
  emit LLVM fast-math flags (`fast`, `nnan`, `ninf`, `nsz`, `reassoc`, `arcp`,
  `contract`, `afn`) on any instruction.
- `crates/codegen` MUST NEVER attach fast-math function attributes
  (`unsafe-fp-math`, `no-nans-fp-math`, `no-infs-fp-math`,
  `no-signed-zeros-fp-math`, `approx-func-fp-math`).

### 4. Object Emission Contract

- Emit ELF64 relocatable object files (`FileType::Object`).
- Prefer `target_machine.write_to_memory_buffer(&module, FileType::Object)` and
  write the resulting bytes via `std::fs::write` (avoiding `write_to_file`'s
  panic on non-UTF-8 `Path`s). `write_to_file(&module, FileType::Object, path)`
  is acceptable only when `path.to_str()` has already been validated.
- Intermediate `.o` files are placed in a temporary directory and removed after
  linking unless the caller explicitly requests `--emit obj`.

### 5. Linker Driver and Runtime Linking Contract

- Invoke `clang` directly via `std::process::Command::new("clang")` (never via
  a shell).
- Default invocation for object-only PoC (Week 1):
  ```text
  clang <obj.o> -o <output_exe>
  ```
- Future invocation with the static runtime archive (`libnjc_runtime.a`, Week 2+):
  ```text
  clang <obj.o> <path/to/libnjc_runtime.a> -lgcc_s -lm -lpthread -ldl -o <output_exe>
  ```
  Generated object files MUST appear before static archives on the command line
  so GNU `ld` resolves runtime symbols in a single pass. Because the runtime
  crate is compiled with `panic = "unwind"` for `std::panic::catch_unwind` at
  `extern "C"` boundaries (`ADR-0005`), `-lgcc_s` (observed in
  `rustc --print native-static-libs` in `llvm-object-and-elf.md` §1.5) is
  required for unwind support; exact static-library flags (`libnjc_runtime.a`,
  `CARGO_LLVM_COV=1` profile-runtime linkage, `libclang-rt` packaging) are
  finalized in the Week 2 linking spike.
- Output executables are standard Linux x86-64 PIE binaries (`ET_DYN` with
  `PT_INTERP` `/lib64/ld-linux-x86-64.so.2`) linked dynamically against system
  `libc` only (plus `libm` / `libgcc_s` if required by the static runtime).
- Generated executables MUST NEVER link `libLLVM*` or any JavaScript engine
  library (`libnode`, `libv8`, `libjavascriptcore`, `libmozjs`, `libquickjs`).
- Linker errors MUST capture stderr, return a structured link error, and ensure
  no stale executable remains at `<output_exe>` (`GOAL.md` §6).
- `clang`'s default system linker (`ld`) is used by default; `-fuse-ld=lld` may
  be supported later as an optional configuration flag.

### 6. Week 1 `elf-poc` Implementation Summary

The Week 1 ELF proof-of-concept worker can implement `crates/codegen` directly
against this contract:

1. Initialize x86 target once; create `TargetMachine` with host Linux x86-64
   triple, CPU `"x86-64"`, features `""`, `RelocMode::PIC`,
   `CodeModel::Default`, and caller-selected `OptimizationLevel` (`None` or
   `Default`).
2. Set `module.set_triple` and `module.set_data_layout`; call `module.verify()`.
3. Emit `.o` bytes via `write_to_memory_buffer(&module, FileType::Object)` (or
   validated `write_to_file`).
4. Link with `clang <obj.o> -o <exe>` (checking exit status and cleaning up
   temp `.o` files).

## Consequences

- **Positive:**
  - Generated binaries are native, ASLR-enabled Linux x86-64 PIE executables
    with zero LLVM or JS-engine runtime dependencies.
  - Works out of the box with both GNU `ld` and `lld` across Linux distros and
    CI runners.
  - Strict IEEE-754 compliance is enforced structurally from Day 1.
  - `write_to_memory_buffer` eliminates non-UTF-8 path panics in `inkwell`.
- **Negative / Trade-offs:**
  - Linking requires `clang` and standard C development files (`libc`, CRT
    objects) on the compilation host (expected per `GOAL.md` §3–4).
  - Baseline `"x86-64"` CPU does not emit AVX2/FMA instructions; acceptable for
    v0.1 correctness-first goals.
  - Non-Linux and non-x86-64 targets remain explicitly unsupported in v0.1.

## Migration

Initial decision for `crates/codegen`. Existing `crates/codegen/tests/toolchain_compat.rs`
already uses `Target::initialize_x86`, `"x86-64"`, `RelocMode::PIC`, and
`CodeModel::Default` and requires no breaking changes. Moving to `lld` as a
default, adding DWARF debug info, or supporting additional targets can be
introduced via a follow-up ADR without changing the language IR or runtime ABI.

## Tests

The following verification checks MUST pass for any emitted native executable
(starting with the Week 1 `elf-poc` integration tests):

1. **Relocatable object check:** `readelf -h <obj.o>` reports `ELF64`,
   `2's complement, little endian`, `UNIX - System V`, `REL (Relocatable file)`,
   `Advanced Micro Devices X86-64`.
2. **Executable header check:** `readelf -h <exe>` reports `ELF64`,
   `2's complement, little endian`, `UNIX - System V`,
   `DYN (Position-Independent Executable file)`, `Advanced Micro Devices X86-64`.
3. **Native symbol check:** `nm -n --defined-only <exe>` contains compiled
   native text (`T`) symbols for `main` and generated function entry points.
4. **No-LLVM / no-JS-engine linkage check (static):** `readelf -d <exe>`
   `DT_NEEDED` (`(NEEDED) Shared library: [...]`) entries contain NO `libLLVM`,
   `libv8`, `libnode`, `libjavascriptcore`, `libmozjs`, or `libquickjs`
   dependencies. Prefer static `readelf -d` over `ldd` so inspection never
   invokes the dynamic loader on untrusted artifacts.
5. **Isolated execution check:** `env -i <exe>` (empty environment, no `PATH`,
   no `LD_LIBRARY_PATH`, no `node`) exits with the expected status and produces
   the expected stdout.
6. **IEEE-754 / no-fast-math check:** Unit test inspects `module.print_to_string()`
   on emitted FP instructions (both `None` and `Default` / `default<O2>`) and
   asserts none of `fast`, `nnan`, `ninf`, `nsz`, `reassoc`, `arcp`, `contract`,
   or `afn` appear.
7. **Failure-path checks:** Invalid LLVM module fails `module.verify()` before
   object emission; linker failure surfaces stderr and does not leave a stale
   output binary.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** Core Linux x86-64 LLVM/ELF backend (`RelocMode::PIC`, `CodeModel::Default`, baseline `"x86-64"`, strict IEEE-754 without fast-math, `write_to_memory_buffer`, `clang` PIE linker driver, static `readelf -d` verification).
- **Provisional / contingent items:** Runtime static-library linkage details until the Week 2 linking spike (OM4: `libnjc_runtime.a` link flags and unwind library selection per `ADR-0005`, `CARGO_LLVM_COV=1` profile-runtime linkage, and `libclang-rt` apt package requirements in CI).
- **Evidence:** [`docs/research/week-01/llvm-object-and-elf.md`](../research/week-01/llvm-object-and-elf.md), `crates/codegen`, CI run `46529689244`.
