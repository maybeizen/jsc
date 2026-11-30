# 2026-11-30-161256 — Week 1 Research: LLVM Backend & ELF Linking

## Summary

Created the Week 1 LLVM object emission and Linux x86-64 ELF linking research
note (`docs/research/week-01/llvm-object-and-elf.md`) and authored proposed ADR
0003 (`docs/adr/0003-llvm-backend-and-elf-linking.md`) specifying the `inkwell
0.11.0` / LLVM 23.1 backend configuration, strict IEEE-754 floating-point
contract, `clang` PIE linker driver contract, future `libnjc_runtime.a` linking
strategy, and native verification assertions for the Week 1 `elf-poc` worker.

## Rationale

`GOAL.md` §3–6, §7.1, §9, §11, §17, §19.2, and §20 require verifying target
toolchain/linker behavior and documenting the backend and ELF linking contract
in an ADR before implementing native object emission and linking in
`crates/codegen`.

## Affected files

- Created `docs/research/week-01/llvm-object-and-elf.md`
- Created `docs/adr/0003-llvm-backend-and-elf-linking.md`
- Created `.agent-changes/2026-11-30-161256-week1-research-llvm-elf/README.md`

## Verification

- Verified `inkwell 0.11.0` APIs directly against the pinned Cargo registry
  source (`src/lib.rs`, `src/targets.rs`, `src/module.rs`, `src/passes.rs`,
  `src/values/instruction_value.rs`), confirming `Target::initialize_x86`,
  `TargetMachine::get_target_data`, `Module::set_triple`,
  `Module::set_data_layout`, `Module::verify`, New Pass Manager
  `Module::run_passes` (`PassManagerBuilder` is absent on LLVM 23.1),
  `TargetMachine::write_to_file` (with its UTF-8 path panic caveat) vs
  `write_to_memory_buffer`, and `FastMathFlags`.
- Verified local host toolchain and linker behavior via read-only commands in a
  temporary directory outside the repository:
  - `clang --version` (23.1.5, `x86_64-pc-linux-gnu`), `llvm-config --version`
    (23.1.5), `ld --version` (GNU ld 2.47), `ld.lld --version` (LLD 23.1.5),
    `readelf` (2.47), `nm` (2.47), `ldd` (glibc 2.44).
  - `clang -dM -E -xc /dev/null` confirmed default `__PIC__ = 2`, `__PIE__ = 2`.
  - `clang -###` confirmed default `/usr/bin/ld` invocation with `-pie` and
    CRT/libc objects; verified `-fuse-ld=lld` also links cleanly.
  - Verified `-fPIC` object (`ET_REL`) links cleanly into PIE (`ET_DYN`),
    `nm` shows `T njc_add` and `T main`, `ldd` shows only `linux-vdso.so.1`,
    `libc.so.6`, and `/lib64/ld-linux-x86-64.so.2`, and `env -i` executes
    cleanly. Confirmed `-fno-PIC` triggers `DT_TEXTREL` warnings under PIE.
  - Verified `clang -S -emit-llvm -O2` emits plain `fadd double` with zero
    fast-math flags and target datalayout
    `e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128`.
  - Verified `rustc --edition=2024 --crate-type=staticlib --print native-static-libs`
    reports `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`.
- Verified `git status --short` shows only owned files created and no temporary
  files left in the repository.

## Outstanding issues

- ADR 0003 is `Status: Proposed` pending coordinator/maintainer acceptance and
  index registration in `docs/adr/README.md`.
- Week 2 runtime ABI ADR should confirm whether `libnjc_runtime.a` builds with
  `panic = "abort"` (consistent with `GOAL.md` §7.7).
- End-to-end Rust `inkwell` -> ELF -> `clang` link verification will be
  exercised by the Week 1 `elf-poc` worker.
