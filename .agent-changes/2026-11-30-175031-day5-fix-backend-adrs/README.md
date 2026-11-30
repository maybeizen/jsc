# Day 5 Acceptance Review Fixes: Backend Linker, Static ELF Inspection, and ADRs 0003 & 0006

## Summary

- Updated `docs/adr/0006-precise-gc-rooting-and-environments.md` (keeping `Status: Proposed`) to:
  - Specify `njc_rt_push_root_frame(ctx, frame_ptr, count: u32)` initializes both `frame_ptr->prev` and `frame_ptr->count`.
  - Mandate both the caller and callee GC rooting contracts for `env` across `JsFnEntry` calls (callers MUST keep callee `JsFunction`/`env` rooted across the call; callees using `env` across safepoints MUST root `env` in `RootFrame` slot `0` on entry).
- Updated `crates/codegen/src/linker.rs` so `link_executable` validates `output_path` first (non-empty, not a directory) and removes any pre-existing stale binary at `output_path` on `EmptyObjectList` and `LinkerSpawn` in addition to `LinkerFailed`.
- Updated `crates/codegen/tests/native_compilation_spike.rs` to add stale-output removal regression checks for `EmptyObjectList` and `LinkerSpawn`.
- Switched ELF dynamic dependency inspection from `ldd` to static `readelf -d <exe>` (`DT_NEEDED` `Shared library: [<soname>]` parsing) in `crates/codegen/tests/native_elf_poc.rs`, `crates/codegen/tests/native_compilation_spike.rs`, and `docs/adr/0003-llvm-backend-and-elf-linking.md` §Tests #4 (keeping `Status: Proposed`).

## Rationale

- Addresses Day 5 independent acceptance review findings:
  - **HIGH (`arch-reviewer` #68 F1) & LOW (#68 F7):** Eliminated an unrooted `env` pointer GC hazard across `JsFnEntry` calls and resolved `RootFrameHeader.count` initialization ambiguity in ADR 0006.
  - **MEDIUM (`backend-reviewer` #67 F2):** Closed the pre-link stale-output gap in `link_executable` so missing `clang` or empty object lists cannot leave a stale executable behind (`GOAL.md` §6).
  - **MEDIUM (`backend-reviewer` #67 F1):** Eliminated invoking the dynamic loader (`ldd`) during static ELF dependency inspection in favor of static `readelf -d` (`DT_NEEDED`).

## Affected files

- `crates/codegen/src/linker.rs` (modified)
- `crates/codegen/tests/native_elf_poc.rs` (modified)
- `crates/codegen/tests/native_compilation_spike.rs` (modified)
- `docs/adr/0003-llvm-backend-and-elf-linking.md` (modified)
- `docs/adr/0006-precise-gc-rooting-and-environments.md` (modified)
- `.agent-changes/2026-11-30-175031-day5-fix-backend-adrs/README.md` (created)

## Verification

- `cargo fmt -p njc-codegen --check`: PASS (`exit 0`; note `cargo fmt --all --check` showed only an unrelated concurrent edit in `crates/test-harness/src/artifacts.rs` owned by `verification-reviewer`).
- `cargo clippy -p njc-codegen --all-targets --locked -- -D warnings`: PASS (`exit 0`, 0 warnings).
- `cargo test -p njc-codegen --locked`: PASS (`exit 0`; 19 passed, 0 failed: 6 unit tests, 9 `native_compilation_spike`, 2 `native_elf_poc`, 2 `toolchain_compat`).

## Outstanding issues

- Low-priority backend items from Phase 1 (`#67` F3 `create_target_machine` triple re-validation / `None` error mapping and `#67` F4 ADR 0003 §Tests #6 FP no-fast-math test) remain deferred per Day 5 fix scope.
- Full workspace `./scripts/coverage.sh` verification is coordinated after all parallel Phase 2 fixes land.
