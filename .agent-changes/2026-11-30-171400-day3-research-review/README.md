# Day 3 Research Addendum, Independent Code & ABI Review, and Integration

## Summary

- Authored targeted Day 3 research addendum in `docs/research/week-01/day3-llvm-abi-and-errors.md` covering SysV AMD64 integer/pointer calling convention, deterministic ELF64 `.o` emission on LLVM `23.1.5`, `OptimizationLevel::None` vs `default<O2>` effects, codegen/emission/linker error taxonomy and stale-output hazards, and exact host ELF verification tool patterns (`file-5.48`, `GNU Binutils 2.47`, `glibc 2.44`).
- Performed independent Phase 2 code and ABI review of `crates/codegen/Cargo.toml`, `crates/codegen/src/{lib,error,target,emit,linker}.rs`, and `crates/codegen/tests/native_compilation_spike.rs` against `ADR-0003` and `GOAL.md`: **PASS** (zero blocking defects, zero `unsafe` blocks, zero fast-math flags, full PIC/PIE and direct `clang` invocation compliance).
- Updated `docs/progress.md` with Day 3 completion evidence, exact 100.00% coverage metrics, ELF verification evidence, known limitations, and Day 4 recommendations, and integrated all Day 3 work onto `dev` in 5 Conventional Commits (without pushing).

## Rationale

Day 3 required locally verified ABI, determinism, optimization, error-handling, and ELF tool evidence before finalizing the minimal `njc-codegen` foundation, followed by an independent compliance review and clean integration gate on `dev` before stopping at the Day 3 checkpoint.

## Affected files

- Created `docs/research/week-01/day3-llvm-abi-and-errors.md`
- Modified `docs/progress.md`
- Created `.agent-changes/2026-11-30-171400-day3-research-review/README.md`

## Verification

- Local host probes (all temporary files under `/tmp` cleaned up via `EXIT` trap):
  - `clang -O2 -fPIC -march=x86-64 -c` + `objdump -d --no-show-raw-insn` verified SysV AMD64 argument registers, 7th stack argument, return registers, callee-saved registers, and 16-byte call alignment.
  - `llc -filetype=obj -relocation-model=pic -mcpu=x86-64` (`-O0` and `-O2`) produced identical SHA-256 hashes across runs 1s apart; verified `source_filename` (`STT_FILE`) and DWARF `-g` (`DW_AT_comp_dir`) sensitivity.
  - `opt -passes='default<O2>'` + `llc` verified constant folding, inlining vs `noinline` tail calls, dead-branch elimination, and branchless `icmp` lowering without fast-math flags.
  - Verified LLVM 23.1.5 / `clang` 23.1.5 / GNU `ld` 2.47 failure diagnostics and ELF tool output patterns (`file`, `readelf -h`, `nm -n --defined-only`, `objdump -d`, `ldd`, `env -i`).
- Full workspace gates after review:
  - `cargo fmt --all --check`: pass
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
  - `cargo test --workspace --locked`: 24/24 passed
  - `cargo build --workspace --release --locked`: pass
  - `./scripts/coverage.sh`: 100.00% regions (265/265), 100.00% functions (36/36), 100.00% lines (262/262) across all workspace production files (`cli/src/main.rs`, `codegen/src/{emit,error,linker,target}.rs`).

## Outstanding issues

- Branch coverage (`--branch`) remains unavailable on stable Rust `1.100.1` (`ADR-0008`).
- `ADR-0001` through `ADR-0008` remain `Status: Proposed` pending maintainer acceptance.
- Higher-level CLI orchestration in Week 2 should also ensure pre-link failures (e.g., IR verification, object emission, or `LinkerSpawn`) remove any pre-existing target executable.
- Stopping at the Day 3 checkpoint; Day 4 / Week 2 work awaits maintainer authorization.
