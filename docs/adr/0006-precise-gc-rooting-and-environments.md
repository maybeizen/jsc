# ADR 0006: Precise GC Rooting and Closure Environments

- **Status:** Proposed (Provisional)
- **Date:** 2026-11-30
- **Owner:** runtime-abi / GC owner (single owner per GOAL.md §14, §19.3)

## Context

`GOAL.md` §7.3, §8.2, and §17.2 require:
- A single-threaded, non-moving, stop-the-world mark-and-sweep collector with an
  iterative marking worklist, configurable allocation thresholds, and a stress
  mode collecting at every eligible allocation.
- Precise rooting that survives LLVM optimizations (`-O2`/`-O3`) without
  relying on conservative native stack scanning, with balanced root push/pop on
  every normal and exceptional exit path and scoped Rust root guards.
- Heap-allocated closure environments supporting shared mutable captures,
  escaping and nested closures, per-iteration `for (let ...)` captures, and a
  uniform callable representation and dynamic calling convention (`receiver` +
  `argc`).

Design synthesis is in
[`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).

## Alternatives

### Rooting strategy
1. **Explicit shadow stack (`RootFrame` linked list on native stack) with opaque runtime registration (chosen).**
   Portable across LLVM versions, trivial to audit in generated LLVM IR and
   Rust, no stackmap parser or custom GC strategy plugin required, and works
   identically in debug and `-O2`/`-O3` builds.
2. **LLVM `gc.statepoint` / stackmaps (`@llvm.experimental.gc.statepoint`).**
   Avoids stack writes on the fast path, but requires complex stackmap table
   parsing, ELF section inspection, and fragile Inkwell/LLVM intrinsic handling.
   Overkill for a non-moving v0.1 collector. Rejected.
3. **Conservative stack scanning (Boehm-style).**
   Explicitly forbidden by `GOAL.md` §8.2 ("Do not depend on conservative
   scanning of LLVM-optimized native stacks"). Rejected.

### Closure environment layout
1. **Heap-allocated `EnvFrame` per lexical scope with `parent` link and inline `JsValue` slots (chosen).**
   One allocation per scope with captured variables (and per iteration for
   captured `for (let ...)` bindings); shared mutable captures simply point to
   the same `EnvFrame` and slot index; uncaptured locals stay on the stack.
2. **One heap-allocated `EnvCell` per captured variable.**
   Simpler slot addressing, but increases allocation count and pointer chasing
   when a scope captures multiple variables. Rejected (though an `EnvFrame`
   with `slot_count == 1` is isomorphic to a single cell).

## Decision

### 1. Collector and Heap Object Header

- **Collector:** Single-threaded, non-moving, stop-the-world mark-and-sweep.
  - All allocated heap objects are linked on an intrusive singly-linked list
    rooted in `RuntimeContext.heap_head`.
  - **Mark phase:** Traces all root sets into an explicit heap-allocated
    iterative worklist (`Vec<*mut HeapObjectHeader>`) — never recursive — to
    prevent native stack overflow on deep graphs.
  - **Sweep phase:** Walks `heap_head`, unlinks and frees unmarked objects
    (`mark == 0`), and clears `mark = 0` on survivors.
  - **Triggers:** Byte-allocation threshold (configurable) plus stress mode
    (`NJC_GC_STRESS=1` / runtime flag) triggering collection at every eligible
    allocation safepoint.
  - Moving, generational, incremental, concurrent GC, and finalizers are
    explicitly excluded from v0.1 (`GOAL.md` §8.2).

- **Uniform 16-byte `HeapObjectHeader` (`crates/runtime-abi`):**
  ```rust
  #[repr(C)]
  pub struct HeapObjectHeader {
      pub next: *mut HeapObjectHeader, // intrusive GC list
      pub kind: u8,                    // HeapObjectKind discriminant
      pub mark: u8,                    // 0 = white, 1 = marked
      pub flags: u16,                  // kind-specific bitflags
      pub size: u32,                   // allocation size / metadata
  }
  ```
  - `HeapObjectKind` (`u8`): `String = 1`, `Object = 2`, `Array = 3`,
    `Function = 4`, `EnvFrame = 5`, `Promise = 6`, `PromiseReaction = 7`,
    `AsyncFrame = 8`.
  - Tracing dispatches on `header.kind` via a static trace table; every
    `JsValue` field with `tag == TAG_HEAP_OBJECT` (`ADR-0004`) and every
    non-null `*mut HeapObjectHeader` field is pushed to the mark worklist if
    `mark == 0`.

### 2. Precise Shadow-Stack Rooting and LLVM Optimization Safety

- **Root frame layout (16-byte header + inline `[JsValue; N]`):**
  ```rust
  #[repr(C)]
  pub struct RootFrameHeader {
      pub prev: *mut RootFrameHeader,
      pub count: u32,
      pub _pad: u32,
  }
  ```
  In LLVM IR, a compiled function with `N > 0` rooted slots allocates a single
  stack object `{ %RootFrameHeader, [N x %JsValue] }`:
  1. Zero-initialize all `N` slots to `TAG_UNDEFINED` (`0`) **before**
     registration.
  2. Call `njc_rt_push_root_frame(ctx, frame_ptr, count: u32)` (an external
     `noinline` `extern "C"` function that initializes both `frame_ptr->prev`
     and `frame_ptr->count = count` and links `frame_ptr` onto
     `ctx.shadow_stack_top`).
  3. Before any GC safepoint (allocation, dynamic call, property access,
     coercion, promise/job operation), store every live managed `JsValue` into
     its assigned slot in `frame`.
  4. On a normal return, `COMPLETION_THROW`, or `COMPLETION_FATAL_UNSUPPORTED`,
     call `njc_rt_pop_root_frame(ctx)`. `COMPLETION_FATAL_INTERNAL` goes
     directly to host exit without touching the shadow stack (ADR 0005).

- **Surviving LLVM optimizations (`-O2`/`-O3`):**
  - `njc_rt_push_root_frame` and `njc_rt_pop_root_frame` are external `noinline`
    ABI functions **without** `nocapture`, `readonly`, or `argmemonly`
    attributes. Passing `frame_ptr` to `push` causes `frame` to escape in LLVM
    alias analysis, so LLVM must assume any subsequent opaque runtime call
    (every safepoint) may read any slot of `frame`, preventing Dead Store
    Elimination and illegal store reordering across safepoints.
  - Additionally, IR verification checks that root frame push/pop pairs are
    balanced on all CFG exits except the direct fatal-internal exit and that
    no unrooted managed temporary is live across a safepoint.
  - On the Rust runtime side, helpers use a scoped RAII `RootGuard<'a>` that
    pushes a `RootFrameHeader` + slots onto `ctx.shadow_stack_top` and pops it
    in `Drop`, guaranteeing balance on early returns.

- **Exhaustive root sets:**
  1. Global object, global lexical environment, and built-in prototypes.
  2. Active compiled and Rust runtime frames via `ctx.shadow_stack_top`.
  3. Microtask job queue (`ctx.job_queue`, `ADR-0007`).
  4. Host unhandled-rejection tracking list (`ADR-0007`).
  5. Active/suspended `AsyncFrame`s (reachable via shadow stack while running,
     or via `PromiseReaction` / `ctx.job_queue` while suspended).

### 3. Closure Environments and Uniform Callable Convention

- **`EnvFrame` (`kind = EnvFrame`):**
  ```rust
  #[repr(C)]
  pub struct EnvFrameHeader {
      pub header: HeapObjectHeader,
      pub parent: *mut EnvFrameHeader, // nullable enclosing environment
      pub slot_count: u32,
      pub _pad: u32,
      // followed inline by [JsValue; slot_count]
  }
  ```
  - Only variables identified as captured by `semantics` capture analysis are
    placed in `EnvFrame`; uncaptured locals remain in stack/shadow-stack slots.
  - Per-iteration `for (let ...)` captures allocate a fresh `EnvFrame` per
    iteration per ECMAScript §14.7.4.3.
  - Lexical `this` for arrow functions is stored in a dedicated captured slot of
    the enclosing `EnvFrame` when captured.

- **Uniform Callable (`JsFunction`, `kind = Function`):**
  ```rust
  pub type JsFnEntry = extern "C" fn(
      ctx: *mut RuntimeContext,
      env: *mut HeapObjectHeader, // null or *mut EnvFrameHeader
      this_val: *const JsValue,   // rooted receiver pointer
      argc: u32,                  // actual argument count
      argv: *const JsValue,       // rooted array of argc JsValues
      out: *mut JsValue,          // rooted output slot (ADR-0005)
  ) -> u32;                       // CompletionStatus

  #[repr(C)]
  pub struct JsFunction {
      pub header: HeapObjectHeader,
      pub entry: JsFnEntry,
      pub env: *mut HeapObjectHeader,  // nullable *mut EnvFrameHeader
      pub name: *mut HeapObjectHeader, // nullable *mut JsString
      pub arity: u32,
      pub flags: u32,                  // IS_ARROW | IS_ASYNC | IS_BUILTIN
  }
  ```
  - All 6 `JsFnEntry` parameters fit in SysV AMD64 GP registers
    (`rdi, rsi, rdx, rcx, r8, r9`) with zero stack-passed parameters.
  - Because `this_val`, `argv`, and `out` point into rooted caller slots,
    arguments and receiver are GC-safe across callee entry safepoints.
  - **Callee `env` rooting contract:** `env` is passed as a raw
    `*mut HeapObjectHeader` register argument and is therefore NOT
    automatically rooted by the register alone. Both invariants are mandatory:
    1. **Caller invariant:** Every caller MUST keep the callee `JsFunction`
       (or its `env` `EnvFrame`) rooted in a caller `RootFrame` / `RootGuard`
       slot across the entire `JsFnEntry` call.
    2. **Callee invariant:** Any callee that accesses `env` across a GC
       safepoint MUST root `env` (tagged as `TAG_HEAP_OBJECT`) in its own
       `RootFrame` (slot `0`) on entry before the first safepoint.
  - Missing arguments (`i >= argc`) read as `TAG_UNDEFINED`; extra arguments
    are evaluated by the caller in left-to-right order and ignored by the
    callee.

## Consequences

- **Positive:** Fully precise, leak-free cycle collection; immune to LLVM
  conservative-stack pitfalls; uniform dynamic call ABI fits in 6 GP registers;
  supports nested, escaping, shared mutable, and per-iteration closures cleanly.
- **Negative:** Every function reaching a safepoint incurs a `RootFrame`
  push/pop and memory stores for live managed values. Acceptable for v0.1;
  functions with no safepoints omit `RootFrame` entirely.
- **Safety:** Every `unsafe` pointer dereference in GC mark/sweep relies on
  strict `HeapObjectHeader` invariants and `TAG_HEAP_OBJECT` validity.

## Migration

None (initial proposed design). Weeks 2–8 may allocate strings/errors via the
same `HeapObjectHeader` layout before the collector sweep loop activates in
Week 9, ensuring zero ABI churn when GC turns on.

## Tests

- Unit tests: `HeapObjectHeader`, `RootFrameHeader`, `EnvFrameHeader`, and
  `JsFunction` layout/offset checks; iterative mark worklist on a 100,000-node
  linked list (no native stack overflow); unreachable cycle reclamation;
  `RootGuard` drop balance on early return.
- Native GC stress tests (`NJC_GC_STRESS=1`, both `-O0` and `-O2`/`-O3`):
  - Live locals and compiler temporaries surviving collection across nested
    calls and thrown exceptions.
  - Escaping closures, shared mutable captures, nested closures, and
    per-iteration `for (let i = ...)` closures surviving aggressive collection.
  - Verification that `ctx.shadow_stack_top` returns to null after script exit.

## Known open issues

- Verify the shadow-stack rooting protocol under LLVM `default<O2>` in the
  Week 2 ABI spike and Week 9 GC stress tests. Cover `RootFrame` registration,
  root publication, and balanced pops on normal, throw, and unsupported exits.
  A fatal-internal completion follows ADR 0005 directly to host exit without
  shadow-stack operations.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** Not yet accepted (`Proposed (Provisional)`).
- **Provisional / contingent items:** Entire GC and closure environment design remains provisional until empirical GC/closure evidence in Week 2 (ABI spike) and Week 9 (GC stress).
- **Evidence:** [`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).
