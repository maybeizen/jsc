# Week 1 Day 3 Research Addendum: SysV AMD64 ABI, Deterministic Emission, Optimization Effects, Error Taxonomy, and ELF Tools

Recorded `2026-11-30` on the local development host. This addendum complements
[`docs/research/week-01/llvm-object-and-elf.md`](llvm-object-and-elf.md) and
[`docs/adr/0003-llvm-backend-and-elf-linking.md`](../../adr/0003-llvm-backend-and-elf-linking.md)
without duplicating Day 2 toolchain, PIC/PIE, data-layout, or Inkwell API findings.
All **Verified Local Facts** come from actual command executions on this host
(`clang`/`opt`/`llc` `23.1.5`, `GNU Binutils 2.47`, `file-5.48`, `glibc 2.44`)
in temporary directories that were removed afterward. **Design Notes** are
clearly separated from measured observations.

Normative context: `GOAL.md` §3–6, §7.1, §8.1, §9, §11, §19.2; `ADR-0001`; `ADR-0003`.

---

## 1. SysV AMD64 Integer & Pointer Calling Convention

### 1.1 Verified Local Facts

Compiled a C probe (`abi_add_i32`, `abi_7args`, `abi_callee`, `abi_caller_callee_saved`)
with `clang -O2 -fPIC -march=x86-64 -c` and disassembled with `objdump -d --no-show-raw-insn`:

```asm
0000000000000000 <abi_add_i32>:
   0:	lea    (%rdi,%rsi,1),%eax
   3:	ret

0000000000000010 <abi_7args>:
  10:	mov    0x8(%rsp),%rax          ; 7th integer arg on stack above return address
  15:	lea    (%rdi,%rsi,2),%rsi      ; arg1=%rdi, arg2=%rsi
  19:	lea    (%rdx,%rdx,2),%rdx      ; arg3=%rdx
  1d:	add    %rsi,%rdx
  20:	lea    (%rcx,%rcx,4),%rcx      ; arg4=%rcx
  24:	add    %rdx,%rcx
  27:	lea    (%rcx,%r8,8),%rcx       ; arg5=%r8
  2b:	sub    %r8,%rcx
  2e:	lea    (%r9,%r9,4),%rdx        ; arg6=%r9
  32:	lea    (%r9,%rdx,2),%rdx
  36:	add    %rcx,%rdx
  39:	lea    (%rax,%rax,2),%rcx
  3d:	lea    (%rax,%rcx,4),%rax
  41:	add    %rdx,%rax               ; 64-bit return value in %rax
  44:	ret

0000000000000050 <abi_caller_callee_saved>:
  50:	push   %r15                    ; callee-saved register saves (3 x 8 = 24 bytes)
  52:	push   %r14                    ; entry %rsp was 8 (mod 16); after 3 pushes
  54:	push   %rbx                    ; %rsp is 0 (mod 16) before `call`
  55:	mov    %rdx,%rbx
  58:	mov    %rsi,%r14
  5b:	call   60 <abi_caller_callee_saved+0x10>
  60:	mov    %rax,%r15
  63:	mov    %r14,%rdi
  66:	call   6b <abi_caller_callee_saved+0x1b>
  6b:	add    %rbx,%r15
  6e:	add    %r15,%rax
  71:	pop    %rbx
  72:	pop    %r14
  74:	pop    %r15
  76:	ret
```

Verified SysV AMD64 integer/pointer ABI summary:

| Aspect | Convention |
|---|---|
| Integer / pointer arguments 1–6 | `%rdi`, `%rsi`, `%rdx`, `%rcx`, `%r8`, `%r9` (`%edi`, `%esi`, ... for 32-bit `i32`) |
| Arguments 7+ | Pushed on the stack right-to-left; 7th arg at `0x8(%rsp)` on callee entry (above 8-byte return address) |
| Integer / pointer return value | `%rax` (`%eax` for `i32`); 128-bit / two-register struct returns use `%rax:%rdx` |
| Callee-saved (non-volatile) registers | `%rbx`, `%rbp`, `%r12`, `%r13`, `%r14`, `%r15` (plus `%rsp`) |
| Caller-saved (scratch) registers | `%rax`, `%rcx`, `%rdx`, `%rsi`, `%rdi`, `%r8`–`%r11`, `%xmm0`–`%xmm15` |
| Stack alignment before `call` | `%rsp` MUST be 16-byte aligned (`%rsp % 16 == 0`) immediately before `call`; inside callee entry, `%rsp % 16 == 8` due to the pushed return address. Single-call leaf-like callers adjust by 8 bytes (e.g., `push %rax` / `pop %rcx`, verified in §3 and §5 below). |
| Variadic calls (e.g. `printf`) | `%al` holds the number of vector (`%xmm`) arguments passed (`xor %eax, %eax` for integer/pointer-only `printf`, verified in §5). |
| Red zone | 128 bytes below `%rsp` (`-0x80(%rsp)` .. `-0x1(%rsp)`) usable by leaf functions at `-O0` (observed `mov %edi, -0x4(%rsp)` in §3). |

### 1.2 Design Notes

- LLVM's default C calling convention (`ccc`, `CallConv::C`) on `x86_64-pc-linux-gnu`
  automatically lowers integer, pointer, and `double` parameters/returns and
  maintains 16-byte stack alignment and callee-saved register preservation.
- When `crates/runtime` exports `extern "C"` functions in Week 2+, generated LLVM
  IR functions calling them with default `ccc` and matching scalar/pointer/`repr(C)`
  types will interoperate directly with Rust without custom calling-convention glue.

---

## 2. Deterministic Object Emission (`FileType::Object` on LLVM 23.1.5)

### 2.1 Verified Local Facts

Compiled identical LLVM IR (`det.ll`, explicit `source_filename`, `datalayout`,
and `triple`) twice across a 1-second wall-clock gap with
`llc -filetype=obj -relocation-model=pic -mcpu=x86-64`:

| Profile | Run 1 SHA-256 | Run 2 SHA-256 (1s later) | `cmp -s` |
|---|---|---|---|
| `-O0` | `41bae9b4642ec40b20cf1517ebd91791e8172f8156330cf29b77a5d446de9baa` | `41bae9b4642ec40b20cf1517ebd91791e8172f8156330cf29b77a5d446de9baa` | **Identical** |
| `-O2` | `5cdd938c8570bf390803690d2133450d30e98469d0c6088b3af08496d045217d` | `5cdd938c8570bf390803690d2133450d30e98469d0c6088b3af08496d045217d` | **Identical** |

Observed sensitivity probes:

1. **Module `source_filename` (`STT_FILE` symbol):** Changing `source_filename`
   from `"njc_det_test"` to `"njc_det_other"` changed the `.o` bytes because
   LLVM emits an ELF `STT_FILE` symbol (`readelf -s` showed
   `1: 0000000000000000 0 FILE LOCAL DEFAULT ABS njc_det_test`).
2. **DWARF debug info (`-g`) and working directory:** Compiling identical C
   source with `clang -g -O2 -fPIC -c` in two different directories (`dirA` vs
   `dirB`) produced **different** `.o` bytes due to `DW_AT_comp_dir` embedding
   the build directory path.

### 2.2 Design Notes

- Repeated `TargetMachine::write_to_memory_buffer(&module, FileType::Object)`
  calls on identical LLVM IR (same `source_filename`, triple, data layout, CPU,
  features, and opt level) produce **byte-for-byte deterministic** ELF64 `.o`
  buffers on LLVM 23.1.5 — there are no embedded wall-clock timestamps in
  non-debug ELF64 relocatable objects.
- **Determinism caveats to preserve as `njc` grows:**
  - Always set a deterministic `module.set_source_file_name(...)` (never embed
    random temp-dir paths in `source_filename`).
  - Avoid iterating `HashMap`/`HashSet` when emitting LLVM globals, functions,
    or basic blocks (use `BTreeMap` or insertion-ordered vectors so IR order is
    deterministic).
  - When DWARF debug info is added in a future milestone, normalize or remap
    `DW_AT_comp_dir` / `DW_AT_name` (equivalent to `-fdebug-prefix-map`) if
    cross-directory reproducible `.o` builds are required.
  - Note that linked ELF executables embed a linker-generated `BuildID[sha1]`
    note (see §5) derived from input content; identical `.o` + linker inputs
    produce identical `BuildID`s, whereas different output/input paths in debug
    sections would change it.

---

## 3. Optimization Level Effects (`None` / `-O0` vs `Default` / `default<O2>`)

### 3.1 Verified Local Facts

Tested an LLVM IR module (`opt_test.ll`) containing:
- `const_arith`: `add i32 20, 22`
- `call_inlined`: calls `helper_inline(20, 22)` (no `noinline`)
- `call_not_inlined`: calls `helper_noinline(20, 22)` (`noinline`)
- `cond_branch_const(i32 %x)`: `icmp eq i32 1, 1` + `br i1`
- `cond_branch_dyn(i32 %x)`: `icmp sgt i32 %x, 0` + `br i1` returning `1` or `0`

Compared unoptimized `llc -O0` against `opt -passes='default<O2>'` + `llc -O2`:

| Case | Debug (`OptimizationLevel::None` / `-O0`) | Release (`default<O2>` + `OptimizationLevel::Default`) |
|---|---|---|
| `const_arith` (`add i32 20, 22`) | IR unchanged; x86-64: `mov $0x16,%eax; add $0x14,%eax; ret` | IR folded to `ret i32 42`; x86-64: `mov $0x2a,%eax; ret` |
| `call_inlined` (`helper_inline`) | Stack-aligned call: `push %rax; mov $0x14,%edi; mov $0x16,%esi; call ...; pop %rcx; ret` | Inlined + folded to `ret i32 42`; x86-64: `mov $0x2a,%eax; ret` (`helper_inline` symbol still emitted because it has external linkage) |
| `call_not_inlined` (`helper_noinline`) | Stack-aligned call: `push %rax; mov $0x14,%edi; mov $0x16,%esi; call ...; pop %rcx; ret` | Preserved as `tail call i32 @helper_noinline(i32 20, i32 22)`; x86-64 sibling tail-call `mov $0x14,%edi; mov $0x16,%esi; jmp ...` |
| `cond_branch_const` (`icmp eq 1, 1` + `br i1`) | Both blocks emitted; red-zone spill `mov %edi,-0x4(%rsp)` | Dead `else_bb` eliminated; IR `add i32 %x, 10`; x86-64: `lea 0xa(%rdi),%eax; ret` |
| `cond_branch_dyn` (`icmp sgt %x, 0` + `br i1`) | Conditional jump: `cmp $0x0,%edi; jle ...; mov $0x1,%eax; ret; xor %eax,%eax; ret` | Branchless select/zext: IR `zext i1 %cmp to i32`; x86-64: `xor %eax,%eax; test %edi,%edi; setg %al; ret` |

### 3.2 Design Notes

- `default<O2>` infers function attributes (`mustprogress nofree norecurse nosync nounwind willreturn memory(none)`)
  and `range(i32 0, 2)` on pure functions automatically without adding any
  fast-math flags.
- Marking helper functions `noinline` reliably prevents inlining under
  `default<O2>` (useful when tests assert that a native call boundary or symbol
  exists in Release builds). Note that LLVM may still convert a tail-position
  call to `jmp` (tail call optimization), which still invokes the target symbol
  without duplicating its body.
- Because `default<O2>` eliminates dead branches and folds constants, native
  integration tests MUST run in both Debug and Release profiles (`GOAL.md` §11,
  §13) to ensure observable behavior matches across both pipelines.

---

## 4. Error-Handling Taxonomy Across Codegen, Emission, Linking, and Execution

### 4.1 Verified Local Facts

Actual LLVM 23.1.5 and `clang` 23.1.5 / GNU `ld` 2.47 failure outputs:

| Stage | Failure Mode | Verified Host Output / Behavior |
|---|---|---|
| Target lookup | Invalid or uninitialized target triple (`invalid-unknown-bogus`) | `llc: error: unable to get target for 'invalid-unknown-bogus', see --version and --triple.` (exit `1`). In Inkwell, `Target::from_triple(&triple)` returns `Err(LLVMString)` when the target is unknown or `Target::initialize_x86` was not called. |
| Module verification | Semantically invalid IR (e.g., SSA dominance violation) | `Instruction does not dominate all uses! ... error: input module is broken!` (exit `1`). In Inkwell, `module.verify()` returns `Err(LLVMString)` containing the verifier diagnostic. |
| Pass pipeline | Invalid New Pass Manager pipeline (`nonexistent<O9>`) | `opt: unknown pass name 'nonexistent<O9>'` (exit `1`). In Inkwell, `module.run_passes(...)` returns `Err(LLVMString)`. |
| Object emission | Backend lowering / MC error (e.g., invalid inline asm mnemonic) | `<inline asm>:1:2: error: invalid instruction mnemonic 'not_a_real_x86_mnemonic'` (exit `1`). In Inkwell, `write_to_memory_buffer` returns `Err(LLVMString)`. |
| Linker invocation | Missing linker driver binary | `Command::new(<missing>).output()` returns `Err(io::Error)` with `ErrorKind::NotFound` (`ENOENT`, OS error 2). |
| Linker execution | Undefined external symbol (`njc_missing_runtime_fn`) | `clang` exits `1`; stderr contains `/usr/bin/ld: ...: undefined reference to 'njc_missing_runtime_fn'` and `clang: error: linker command failed with exit code 1`. |
| Stale output on link failure | Pre-existing executable at `-o <path>` when `clang` link fails | Verified: GNU `ld`/`clang` **unlinked** the pre-existing `stale_out` when `ld` failed (`STALE BINARY STILL EXISTS: NO`). **However**, any failure *before* `ld` runs (target lookup, IR verify, pass pipeline, object emission, I/O error, or missing `clang`) does **not** touch a pre-existing `<output_exe>`. |

### 4.2 Design Notes (Recommended Error Taxonomy for `crates/codegen`)

To satisfy `GOAL.md` §6 ("Compiler errors must not result in a stale output
binary being mistaken for a successful build") and `ADR-0003` §2/§4/§5,
`crates/codegen` should distinguish structured error variants rather than
flattening everything into `String`:

1. **`UnsupportedTarget` / `TargetInit`**: non-x86-64/non-Linux triple, `Target::from_triple` failure, or `create_target_machine` returning `None`.
2. **`ModuleVerification`**: `module.verify()` returned `Err(LLVMString)` — always caught *before* pass execution or object emission.
3. **`OptimizationPass`**: `module.run_passes(...)` returned `Err(LLVMString)` (e.g., invalid pipeline string).
4. **`ObjectEmission`**: `target_machine.write_to_memory_buffer(&module, FileType::Object)` returned `Err(LLVMString)`.
5. **`Io`**: filesystem errors creating temp dirs, writing `.o` bytes, removing stale outputs, or spawning child processes (distinguishing `LinkerNotFound` when `err.kind() == ErrorKind::NotFound`).
6. **`LinkFailed { status, stderr, stdout }`**: `clang` returned a non-zero exit status (or was terminated by signal); preserves captured stderr for diagnostics.
7. **Stale-output prevention invariant:** Whenever a high-level compile/link entry
   point targets an explicit `output_path`, either:
   - remove any pre-existing file at `output_path` on failure (ignoring `NotFound`),
     and/or
   - link into a temp path in the target directory and atomically `rename` on
     success, explicitly removing any pre-existing `output_path` if compilation
     or linking fails.
   Relying solely on `clang`/`ld` to unlink `-o` is insufficient for pre-link
   errors (IR verification, emission, or missing `clang`).

---

## 5. ELF Artifact Verification Tools & Expected Host Output Patterns

### 5.1 Verified Tool Versions on Local Host

- `file`: `file-5.48`
- `readelf`, `nm`, `objdump`: `GNU Binutils 2.47`
- `ldd`: `ldd (GNU libc) 2.44`

### 5.2 Verified Output Patterns (`hello.o` and linked PIE `hello`)

Compiled a minimal LLVM IR module (`njc_entry` `noinline` returning `42` +
`main` calling `printf("%d\n", njc_entry())`) via `llc -filetype=obj -relocation-model=pic -mcpu=x86-64 -O2` and `clang hello.o -o hello`:

1. **`file <obj.o>`:**
   ```text
   <path>/hello.o: ELF 64-bit LSB relocatable, x86-64, version 1 (SYSV), not stripped
   ```
   Expected substrings: `ELF 64-bit LSB relocatable`, `x86-64`, `SYSV`.

2. **`file <exe>`:**
   ```text
   <path>/hello: ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), dynamically linked, interpreter /lib64/ld-linux-x86-64.so.2, BuildID[sha1]=..., for GNU/Linux 6.1.0, not stripped
   ```
   Expected substrings: `ELF 64-bit LSB pie executable`, `x86-64`, `dynamically linked`, `interpreter /lib64/ld-linux-x86-64.so.2`.

3. **`readelf -h <obj.o>`:**
   - `Class:                             ELF64`
   - `Data:                              2's complement, little endian`
   - `OS/ABI:                            UNIX - System V`
   - `Type:                              REL (Relocatable file)`
   - `Machine:                           Advanced Micro Devices X86-64`

4. **`readelf -h <exe>`:**
   - `Class:                             ELF64`
   - `Data:                              2's complement, little endian`
   - `OS/ABI:                            UNIX - System V`
   - `Type:                              DYN (Position-Independent Executable file)`
   - `Machine:                           Advanced Micro Devices X86-64`
   - Non-zero `Entry point address` (e.g., `0x1040`).

5. **`nm -n --defined-only <obj.o>` / `<exe>`:**
   - Object:
     ```text
     0000000000000000 r .L.fmt
     0000000000000000 T njc_entry
     0000000000000010 T main
     ```
   - Executable (filtered to `main|njc_`):
     ```text
     0000000000001140 T njc_entry
     0000000000001150 T main
     ```
   - Expected pattern: uppercase `T` (global text/code symbol) for `main` and each exported generated function entry point.

6. **`objdump -d --no-show-raw-insn <obj.o>`:**
   - Header: `file format elf64-x86-64`
   - `Disassembly of section .text:` with labeled symbols `<njc_entry>:` and `<main>:`, showing native x86-64 instructions (`mov $0x2a,%eax; ret`, RIP-relative `lea 0x0(%rip),%rdi`, `xor %eax,%eax` before variadic `printf` call, `push %rax`/`pop %rcx` 16-byte stack alignment).

7. **`ldd <exe>`:**
   ```text
   	linux-vdso.so.1 (0x...)
   	libc.so.6 => /usr/lib/libc.so.6 (0x...)
   	/lib64/ld-linux-x86-64.so.2 => /lib64/ld-linux-x86-64.so.2 (0x...)
   ```
   - Forbidden substrings (`GOAL.md` §2, §11; `ADR-0003` §5): `libLLVM`, `libv8`, `libnode`, `libjavascriptcore`, `libmozjs`, `libquickjs`.

8. **Isolated execution (`env -i <exe>`):**
   - Prints `42\n` and exits `0` with an empty environment (no `PATH`, `LD_LIBRARY_PATH`, LLVM, or Node.js).

### 5.3 Design Notes

- In integration tests, check `readelf -h` fields (`ELF64`, `little endian`, `UNIX - System V`, `REL`/`DYN`, `Advanced Micro Devices X86-64`), `nm` `T` symbols, `ldd` forbidden-library denylist, and `Command::env_clear()` execution rather than hardcoding addresses, `BuildID` hashes, or distro-specific `libc.so.6` paths (`/usr/lib/libc.so.6` on Arch vs `/lib/x86_64-linux-gnu/libc.so.6` on Ubuntu CI).
