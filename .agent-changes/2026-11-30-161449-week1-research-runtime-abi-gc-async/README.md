# Week 1 Runtime ABI, Completion, GC, Closures, and Async Design

## Summary

Created the Week 1 runtime architecture synthesis note and four proposed ADRs
(`ADR-0004` through `ADR-0007`) defining a unified, conflict-free proposed
design for NativeJS (`njc`):

- **Value Representation & ABI (`ADR-0004`):** Fixed-layout 16-byte
  `#[repr(C)] JsValue { tag: u64, payload: u64 }` (matching SysV AMD64
  `{ i64, i64 }` two-register lowering between `rustc` and Inkwell without
  padding/coercion mismatches), tags `0..=5` (`TAG_UNDEFINED = 0` for GC-safe
  zero-init, `TAG_NULL = 1`, `TAG_BOOLEAN = 2`, `TAG_NUMBER = 3` preserving
  IEEE-754 binary64 bits, `TAG_HEAP_OBJECT = 4`, internal `TAG_EMPTY = 5`),
  `RUNTIME_ABI_VERSION = 1`, zero Rust-layout types across FFI, NaN-boxing
  deferred.
- **Explicit Completion Propagation (`ADR-0005`):** Scalar `CompletionStatus`
  (`u32`: `0=Normal`, `1=Throw`, `2=FatalUnsupported`, `3=FatalInternal`)
  returned in `eax` with explicit `out: *mut JsValue` (avoiding SysV `sret` and
  hidden exception side-channels), uncatchable fatals bypassing JS
  `try/catch/finally`, intra-function `finally` completion state lowering, no
  Rust panic unwinding across `extern "C"`, and distinct exit codes (`0/1/2/3`).
- **Precise GC Rooting & Closure Environments (`ADR-0006`):** Single-threaded
  non-moving stop-the-world mark-and-sweep collector with iterative mark
  worklist, 16-byte `HeapObjectHeader`, explicit `RootFrame` shadow stack with
  opaque `noinline` push/pop surviving LLVM `-O2`/`-O3`, Rust RAII `RootGuard`,
  heap-allocated `EnvFrame` closure environments (including per-iteration loop
  captures), `JsFunction` callable, and 6-register uniform `JsFnEntry` call ABI.
- **Native Async Continuations (`ADR-0007`):** Native two-part state-machine
  lowering (entry wrapper + `AsyncResumeFn` jump table; no bytecode
  interpreter), GC-traced heap `AsyncFrame` holding state, live locals,
  captured env, and `try/finally` pending completions across `await`, GC-rooted
  FIFO microtask queue drained by host, and deterministic exit policy (`1` for
  unhandled rejections, `0` for pending promises with no queued jobs).

## Rationale

`GOAL.md` §12, §14, and §17.2 require designing value representation, completion
propagation, precise GC rooting, closure-compatible calling conventions, and
native async continuations together in Week 1 so later milestones (Weeks 2–22)
never conflict on layout, ABI, rooting, or scheduling invariants.

## Affected files

Created (all unstaged per coordinator instructions):
- `docs/research/week-01/runtime-abi-gc-async.md`
- `docs/adr/0004-value-representation-and-abi.md`
- `docs/adr/0005-explicit-completion-propagation.md`
- `docs/adr/0006-precise-gc-rooting-and-environments.md`
- `docs/adr/0007-async-continuation-design.md`
- `.agent-changes/2026-11-30-161449-week1-research-runtime-abi-gc-async/README.md`

No existing files were modified or removed.

## Verification

- Documentation-only design task; no Rust source files or Cargo manifests were
  modified, so no code build or unit test execution was applicable.
- Manually cross-checked all 4 ADRs and the synthesis note against `GOAL.md`
  (§7.3, §7.7, §7.8, §8, §9, §12, §14, §17.2, §19.2), `docs/adr/0000-template.md`,
  and `docs/runtime-abi.md` for template conformance (`Status: Proposed`, Date
  `2026-11-30`), cross-ADR layout/ABI/GC/completion consistency, and file
  ownership boundaries.
- Verified via `git status --short` that only the 6 owned files were created
  and no forbidden files were touched.

## Outstanding issues

- All 4 ADRs are `Status: Proposed` pending maintainer review and acceptance;
  `docs/adr/README.md` and `docs/runtime-abi.md` are intentionally untouched
  until coordinated integration.
- Open maintainer decisions documented in
  `docs/research/week-01/runtime-abi-gc-async.md` §6: NaN bit preservation vs.
  canonicalization, runtime `panic = "abort"` vs. `catch_unwind` diagnostic
  wrapper, confirmation of exit code `1` on unhandled rejections, and pinning
  ECMAScript edition / Test262 commit / Node.js oracle version.
- Week 2 ABI spike (Inkwell + `rustc` `extern "C"` round-trip test) is required
  to empirically validate the SysV AMD64 register lowering before expanding
  codegen.
