# Week 1 Research: LLVM Object Emission and Linux x86-64 ELF Linking

Recorded `2026-11-30` on the local development host. This note separates
**verified local facts** (copied from actual command output and the pinned
`inkwell 0.11.0` crate source) from **proposed decisions** (formalized in
[`docs/adr/0003-llvm-backend-and-elf-linking.md`](../../adr/0003-llvm-backend-and-elf-linking.md)).

Normative context: `GOAL.md` §3–6, §7.1, §9, §11, §14, §17, §19.2, §20;
`docs/adr/0001-toolchain-and-dependency-pins.md`;
`docs/research/week-01/toolchain-compat.md`.

---

> Day 6 accepted the core backend in [ADR 0003](../../adr/0003-llvm-backend-and-elf-linking.md). The panic alternatives below predate [ADR 0005](../../adr/0005-explicit-completion-propagation.md). Runtime archive linkage remains provisional.

## 1. Verified Local Host & Tool Facts

### 1.1 Toolchain and Linker Versions

| Command | Actual Output |
|---|---|
| `clang --version` | `clang version 23.1.5` / `Target: x86_64-pc-linux-gnu` / `Thread model: posix` / `InstalledDir: /usr/bin` |
| `llvm-config --version` | `23.1.5` |
| `llvm-config --host-target` | `x86_64-pc-linux-gnu` |
| `ld --version \| head -n 1` | `GNU ld (GNU Binutils) 2.47` (`/usr/bin/ld`) |
| `ld.lld --version` | `LLD 23.1.5 (compatible with GNU linkers)` (`/usr/bin/ld.lld`) |
| `readelf --version \| head -n 1` | `GNU readelf (GNU Binutils) 2.47` (`/usr/bin/readelf`) |
| `nm --version \| head -n 1` | `GNU nm (GNU Binutils) 2.47` (`/usr/bin/nm`) |
| `ldd --version \| head -n 1` | `ldd (GNU libc) 2.44` (`/usr/bin/ldd`) |

### 1.2 Clang Default Target, PIE/PIC, and Linker Invocation

Probed with `clang -dM -E -xc /dev/null | grep -E '__PIE__|__PIC__|__x86_64__|__LP64__'`:

```text
#define __LP64__ 1
#define __PIC__ 2
#define __PIE__ 2
#define __x86_64__ 1
```

Probed with `clang -### <obj.o> -o <out>` (linking a `-fPIC` object):

- Default linker invoked by `clang` on this host: `/usr/bin/ld` (GNU ld 2.47).
- Default link flags include: `-m elf_x86_64 -pie -dynamic-linker /lib64/ld-linux-x86-64.so.2`, CRT objects `Scrt1.o`, `crti.o`, `crtbeginS.o`, `crtendS.o`, `crtn.o`, and libraries `-lgcc --as-needed -lgcc_s --no-as-needed -lc`.
- With `-fuse-ld=lld`: invokes `/usr/bin/ld.lld` (LLD 23.1.5) and produces an equivalent ELF64 PIE executable.

### 1.3 PIC vs Non-PIC Relocation Experiment

Compiled a minimal C file (`njc_add` + `main` calling `printf`) in a temporary
directory outside the repo:

- **`clang -c -fPIC` (relocatable object):**
  - `readelf -h`:
    ```text
    Class:                             ELF64
    Data:                              2's complement, little endian
    OS/ABI:                            UNIX - System V
    Type:                              REL (Relocatable file)
    Machine:                           Advanced Micro Devices X86-64
    ```
  - `clang <obj.o> -o <out>` (default PIE link): succeeds with zero warnings.
  - `readelf -h <out>`:
    ```text
    Class:                             ELF64
    Data:                              2's complement, little endian
    OS/ABI:                            UNIX - System V
    Type:                              DYN (Position-Independent Executable file)
    Machine:                           Advanced Micro Devices X86-64
    ```
  - `nm -n --defined-only <out> | grep -E 'main|njc_add'`:
    ```text
    0000000000001140 T njc_add
    0000000000001160 T main
    ```
  - `ldd <out>`:
    ```text
    linux-vdso.so.1 (0x...)
    libc.so.6 => /usr/lib/libc.so.6 (0x...)
    /lib64/ld-linux-x86-64.so.2 => /usr/lib64/ld-linux-x86-64.so.2 (0x...)
    ```
  - `env -i <out>`: prints `42` and exits `0`.
- **`clang -c -fno-PIC` (static relocations) linked with default `clang` (PIE):**
  - GNU `ld` emits warnings and forces a text relocation:
    ```text
    /usr/bin/ld: .../main_nopic.o: warning: relocation in read-only section `.text'
    /usr/bin/ld: warning: creating DT_TEXTREL in a PIE
    ```
  - Linking with `clang -no-pie` produces `Type: EXEC (Executable file)` instead of PIE.
  - Note: on stricter linkers (such as `lld` or hardened distros with `-z text`), linking non-PIC object code into a PIE fails with a hard relocation error.

### 1.4 LLVM 23.1.5 Data Layout and Default Floating-Point IR

Probed with `echo 'double add(double a, double b) { return a + b; }' | clang -S -emit-llvm -O2 -xc - -o -`:

```llvm
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"
define dso_local noundef double @add(double noundef %0, double noundef %1) local_unnamed_addr #0 {
  %3 = fadd double %0, %1
  ret double %3
}
```

Verified: even at `-O2`, LLVM emits plain `fadd double` with **no** fast-math flags (`nnan`, `ninf`, `nsz`, `reassoc`, `arcp`, `contract`, `afn`, or `fast`).

### 1.5 Rust `staticlib` Native Link Dependencies

Probed with `rustc --edition=2024 --crate-type=staticlib --print native-static-libs` on a minimal `#[unsafe(no_mangle)] pub extern "C"` Rust file:

```text
note: native-static-libs: -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc
```

### 1.6 Verified `inkwell 0.11.0` / LLVM 23.1 APIs

Inspected directly in the pinned Cargo registry source
(`inkwell-0.11.0/src/{lib.rs, targets.rs, module.rs, passes.rs, values/instruction_value.rs}`):

1. **Target initialization (`inkwell::targets`):**
   - `Target::initialize_x86(&InitializationConfig::default())` (gated by `feature = "target-x86"`, which is enabled in root `Cargo.toml` per ADR 0001).
   - Internally synchronized with `TARGET_LOCK: LazyLock<RwLock<()>>`; safe to call multiple times, though wrapping in `std::sync::Once` is cleaner.
2. **Triple and Target lookup (`inkwell::targets`):**
   - `TargetMachine::get_default_triple() -> TargetTriple`
   - `TargetTriple::create(triple: &str) -> TargetTriple` (e.g. `"x86_64-pc-linux-gnu"`)
   - `Target::from_triple(&triple) -> Result<Target, LLVMString>`
3. **`TargetMachine` creation (`inkwell::targets`):**
   - ```rust
     target.create_target_machine(
         &triple,
         cpu: &str,                  // e.g. "x86-64"
         features: &str,             // e.g. ""
         level: OptimizationLevel,   // None | Less | Default | Aggressive
         reloc_mode: RelocMode,      // Default | Static | PIC | DynamicNoPic
         code_model: CodeModel,      // Default | JITDefault | Small | Kernel | Medium | Large
     ) -> Option<TargetMachine>
     ```
   - `OptimizationLevel` (`inkwell::OptimizationLevel`): `None = 0`, `Less = 1`, `Default = 2`, `Aggressive = 3`. This configures the **backend codegen** optimization level (`LLVMCodeGenOptLevel`).
   - `TargetMachineOptions` + `target.create_target_machine_from_options(&triple, options)` is also available (`#[llvm_versions(18..)]`) if explicit ABI selection is needed later.
4. **Module triple & data layout (`inkwell::module::Module`):**
   - `let target_data = target_machine.get_target_data();`
   - `let data_layout = target_data.get_data_layout();`
   - `module.set_triple(&triple);`
   - `module.set_data_layout(&data_layout);`
   - Setting both before verification/optimization ensures LLVM IR passes and target lowering agree on pointer sizes, alignment, and SysV AMD64 ABI layout.
5. **Module verification (`inkwell::module::Module`):**
   - `module.verify() -> Result<(), LLVMString>`
6. **IR optimization passes (`inkwell::module::Module`, `inkwell::passes::PassBuilderOptions`):**
   - **Important LLVM 23.1 fact:** Legacy `PassManagerBuilder` is gated `#[llvm_versions(..=16)]` in `inkwell 0.11.0` and does **not** exist under `llvm23-1`.
   - IR-level optimization passes MUST use LLVM's New Pass Manager:
     ```rust
     let pass_opts = PassBuilderOptions::create();
     module.run_passes("default<O2>", &target_machine, pass_opts)?;
     ```
   - For debug/unoptimized builds (`OptimizationLevel::None`), skip `run_passes` (or run only verification).
7. **Object emission (`inkwell::targets::TargetMachine`):**
   - `target_machine.write_to_file(&module, FileType::Object, path: &Path) -> Result<(), LLVMString>`
   - **Caveat verified in `targets.rs:1251`:** `write_to_file` calls `path.to_str().expect("Did not find a valid Unicode path string")` and will **panic** on non-UTF-8 `Path` values.
   - Alternative: `target_machine.write_to_memory_buffer(&module, FileType::Object) -> Result<MemoryBuffer<'static>, LLVMString>` avoids the UTF-8 path panic and allows atomic write-to-temp + rename via `std::fs`.
8. **Fast-math flags (`inkwell::values::{InstructionValue, FastMathFlags}`):**
   - `InstructionValue::can_use_fast_math_flags`, `get_fast_math_flags`, `set_fast_math_flags`.
   - `FastMathFlags` bitflags: `AllowReassoc`, `NoNaNs`, `NoInfs`, `NoSignedZeros`, `AllowReciprocal`, `AllowContract`, `ApproxFunc`.
   - Default for newly built LLVM FP instructions is empty (`FastMathFlags::empty()`).

---

## 2. Proposed Decisions (Detailed in ADR 0003)

The following recommendations are proposed for acceptance in ADR 0003:

1. **Target configuration:** Linux x86-64 SysV ABI (`x86_64-pc-linux-gnu` / host default x86-64 Linux triple), baseline CPU `"x86-64"` with empty feature string `""` (ensuring portability across all x86-64 machines rather than host-specific AVX/AVX-512), `RelocMode::PIC`, `CodeModel::Default`.
2. **Optimization levels:**
   - Default (`njc build`): `OptimizationLevel::None`, no LLVM IR optimization pipeline.
   - Release (`njc build --release`): `OptimizationLevel::Default` (`-O2`) plus New Pass Manager `"default<O2>"` via `module.run_passes`.
   - Always run `module.verify()` before IR optimization (if enabled) and before object emission.
3. **Strict IEEE-754 floating-point policy (`GOAL.md` §7.1, §9):**
   - Never call `set_fast_math_flags` or attach fast-math function attributes (`unsafe-fp-math`, `no-nans-fp-math`, `no-infs-fp-math`, `no-signed-zeros-fp-math`, `approx-func-fp-math`).
   - Add a unit test inspecting emitted LLVM IR (`module.print_to_string()`) for FP operations to assert none of `fast`, `nnan`, `ninf`, `nsz`, `arcp`, `contract`, `afn`, or `reassoc` appear.
4. **Object emission & stale-output prevention (`GOAL.md` §6):**
   - Emit ELF64 relocatable objects (`FileType::Object`). Prefer `write_to_memory_buffer` + write (or validate UTF-8 before `write_to_file`).
   - Emit intermediate `.o` files into a temporary directory (deleted on drop) unless `--emit obj` is requested.
   - Link into a temporary output path and atomically rename (or remove any prior output on failure) so a failed compile/link never leaves a stale executable.
5. **Linker driver (`clang`):**
   - Invoke `clang` directly via `std::process::Command::new("clang")` (no shell).
   - Emit standard Linux PIE executables (default `clang` behavior with `RelocMode::PIC` objects).
   - Use `clang`'s default system linker (`ld`) by default so hosts and CI runners without `lld` installed work out of the box; allow an optional linker override (e.g. `-fuse-ld=lld`) via future config/env if desired.
   - Never pass LLVM libraries (`-lLLVM*`) or JS engine libraries to the linker.
6. **Future static runtime (`libnjc_runtime.a`) linking strategy:**
   - Build `crates/runtime` as a `staticlib` (`libnjc_runtime.a`) exporting `extern "C"` ABI functions defined in `crates/runtime-abi`.
   - Link order: `clang <generated.o> <libnjc_runtime.a> -lm -lpthread -ldl -o <out>` (objects before archives, required by GNU `ld` single-pass archive resolution; add `-lgcc_s` if needed by Rust panic/unwind policy, though `GOAL.md` §7.7 forbids unwinding Rust panics across generated frames, so `panic = "abort"` for the runtime staticlib is a strong Week 2 candidate).
7. **Native verification strategy (`GOAL.md` §11):**
   - Every native integration / PoC verification checks:
     1. `readelf -h <bin>`: `Class: ELF64`, `Data: 2's complement, little endian`, `OS/ABI: UNIX - System V`, `Type: DYN (Position-Independent Executable file)`, `Machine: Advanced Micro Devices X86-64`.
     2. `nm -n --defined-only <bin>`: contains compiled native text symbols (`T main`, `T <generated_symbol>`).
     3. `ldd <bin>`: contains zero `libLLVM`, `libv8`, `libnode`, `libjavascriptcore`, `libmozjs`, `libquickjs` entries; only standard system/C runtime libraries (`libc.so.6`, `ld-linux-x86-64.so.2`, `linux-vdso.so.1`, and `libm.so.6`/`libgcc_s.so.1` once runtime is linked).
     4. `env -i <bin>`: runs in an empty environment with no `PATH`, `LD_LIBRARY_PATH`, or `node`, producing the expected stdout and exit code.

---

## 3. Edge Cases & Unresolved Questions

- **Non-UTF-8 output paths:** Handled cleanly if `crates/codegen` uses `write_to_memory_buffer` + `std::fs::write` instead of `write_to_file`.
- **Runtime panic strategy (`panic = "abort"` vs `unwind`):** `GOAL.md` §7.7 forbids unwinding Rust panics through generated frames. Confirm in Week 2 ABI ADR whether `libnjc_runtime.a` builds with `panic = "abort"` (which also simplifies/eliminates `-lgcc_s` unwind dependencies).
- **CI linker availability:** GitHub Actions Ubuntu runners provide GNU `ld` with `clang` automatically; `lld` is a separate package (`lld-23`). Defaulting to `clang`'s system linker avoids an extra CI failure mode while remaining compatible with `-fuse-ld=lld`.
- **Debug info (DWARF):** Deferred beyond Week 1 PoC; `TargetMachine` and `DIBuilder` support DWARF emission on ELF64 without changing the linking contract.
- **FP edge cases for later weeks:** IEEE-754 `frem` (`%`), `**` (`pow`), and `NaN` canonicalization / `-0.0` stringification will be verified against ECMAScript spec tests in Weeks 3–6, not delegated to C fast-math.
