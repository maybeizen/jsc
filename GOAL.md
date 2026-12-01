# GOAL.md --- NativeJS (`njc`) — Native JavaScript Compiler

> Status: Proposed engineering charter \| Horizon: 24 weeks \| Target: experimental v0.1

## 1. Mission

Build an experimental ahead-of-time (AOT) compiler that translates ordinary JavaScript source into native Linux x86-64 executables. Implement a meaningful, documented subset of ECMAScript with correct observable behavior, a custom runtime, garbage collection, closures, promises, and async/await. The project is a compiler, not an interpreter, transpiler, Node.js packager, or wrapper around an existing JavaScript engine.

The six-month horizon is a planning target, not a guarantee. Prioritize correctness and a working end-to-end system over feature count. A smaller correct implementation is preferable to a broad implementation with silent semantic deviations.

## 2. Non-negotiable principles

-   Accept standard JavaScript syntax; do not introduce a dialect, mandatory annotations, or compiler-specific syntax.
-   Preserve ECMAScript observable semantics for every supported operation. Unsupported constructs must receive actionable diagnostics, not silently different behavior.
-   Never execute an AST or bytecode instruction stream as the primary execution model. All user function bodies must be lowered to native code ahead of execution.
-   Runtime calls implementing dynamic operations, allocation, dispatch, scheduling, and garbage collection are permitted and expected.
-   Do not embed V8, JavaScriptCore, SpiderMonkey, QuickJS, Node.js, or another JS engine in generated executables. Node.js may be used as a test oracle only.
-   Do not claim full ECMAScript compliance, Node.js compatibility, or superior performance without evidence.
-   Keep every milestone buildable, testable, and documented. No placeholder implementations presented as completed features.

## 3. Deliverable and success definition

The release must provide a CLI that accepts a supported `.js` program, generates native object code, links the custom runtime, and produces an executable that runs without a JavaScript engine installed. System libraries and the platform loader are allowed; a fully static ELF is not required. The compiler itself may require LLVM and a system linker.

Illustrative acceptance program:

``` js
"use strict";
function makeCounter(start) {
  let count = start;
  return () => ++count;
}
async function main() {
  const next = makeCounter(40);
  const data = { values: [next(), next()], label: "answer" };
  const result = await Promise.resolve(data.values[1]);
  console.log(data.label, result);
}
main();
```

Expected output: `answer 42`. This example is a release acceptance test, not a claim of current functionality.

## 4. Technology and platform

Use stable Rust, a Cargo workspace, Oxc for parsing, LLVM through a compatible Rust binding such as Inkwell, and a native linker (initially clang as linker driver). Pin mutually compatible versions of LLVM, Rust bindings, parser, and toolchain; verify compatibility in a week-one spike rather than assuming latest versions interoperate. Use Linux x86-64 SysV ABI and ELF initially. Cross-compilation, Windows, macOS, WASM, and alternate backends are deferred.

Use a custom language-level IR above LLVM IR. Do not let parser AST structures or LLVM-specific types become the public contract of the runtime. Use Rust for runtime implementation and a documented C-compatible boundary between generated code and runtime. Prefer established dependencies for infrastructure, not for implementing the JavaScript execution engine.

## 5. Proposed workspace

``` text
crates/
  cli/          # commands, configuration, process orchestration
  frontend/     # parser adapter, source spans, feature validation
  semantics/    # binding resolution, scopes, capture analysis
  ir/           # typed internal IDs, CFG, instructions, verifier
  lowering/     # AST to language IR
  optimize/     # conservative language-level transformations
  codegen/      # LLVM lowering, object emission, linking
  runtime-abi/  # shared layout, signatures, ABI version
  runtime/      # values, objects, strings, GC, promises, jobs
  diagnostics/  # source-aware errors
  test-harness/ # execution, differential and conformance tests
 tests/
  fixtures/
  differential/
  integration/
  conformance/
  stress/
 docs/
  architecture/
  adr/
  compatibility.md
  runtime-abi.md
  testing.md
 examples/
```

Names are proposed and may be refined through an architecture decision record (ADR). Keep dependency direction acyclic. Runtime must not depend on the frontend or code generator. Shared ABI definitions must have one authoritative source.

## 6. Compilation pipeline

1.  Read UTF-8 source and retain source spans.
2.  Parse using Oxc; report syntax errors.
3.  Validate the supported language subset, including unsupported syntax inside unreachable code.
4.  Resolve lexical bindings, declaration instantiation, captures, and control-flow targets.
5.  Lower to custom IR with explicit evaluation order, basic blocks, calls, branches, exceptional edges, and source locations.
6.  Verify IR invariants, then apply conservative optimizations.
7.  Lower to LLVM IR using the runtime ABI; verify LLVM modules.
8.  Emit native object files and link runtime and platform libraries.
9.  Run executable only when explicitly requested by CLI or test harness.

Keep intermediate dumps available for debugging. Compiler errors must not result in a stale output binary being mistaken for a successful build.

## 7. Language scope and semantic contract

Use a pinned published ECMAScript specification as the normative reference, with Test262 as a conformance corpus. Start with strict-mode scripts (including scripts explicitly using `"use strict"`); reject unsupported sloppy-mode behavior rather than silently imposing strict semantics on arbitrary source. Document the accepted entry-point format. Modules are a stretch goal. Maintain a feature matrix with supported, partial, deferred, and unsupported statuses and links to tests.

### 7.1 Primitive values and operators --- required

Support undefined, null, booleans, Number, and String. Number is IEEE-754 binary64, including NaN, infinities, signed zero, and rounding behavior. Support numeric literals, string literals, basic template literals without tags, unary `+`, `-`, `!`, `typeof`, arithmetic `+ - * / % **`, relational comparisons, strict equality, loose equality, logical `&& ||`, nullish coalescing, conditional expressions, and basic assignment/update operators. Bitwise operators are a later milestone within scope if time permits.

Implement coercion using explicit spec-inspired operations (ToPrimitive, ToNumber, ToString, ToBoolean, equality and relational algorithms) for supported values. Preserve operand evaluation order and short-circuiting. Do not use Rust casts, LLVM fast-math, or host string conversion as substitutes for ECMAScript semantics. Number parsing and formatting require dedicated tests. Symbol and BigInt are deferred; reject explicit unsupported constructs and report unsupported runtime operations when static rejection is impossible.

### 7.2 Bindings and control flow --- required

Support `let`, `const`, `var`, block scope, lexical shadowing, temporal dead zones, function declaration hoisting, var initialization, assignment, `if/else`, `while`, `do/while`, classic `for`, `break`, `continue`, and `return`. Include `switch` if the core is stable. Preserve per-iteration lexical bindings when captured. Handle const assignment and unresolved identifiers correctly, including the special behavior of `typeof` on an unresolvable reference. Unsupported labels, destructuring, and advanced iteration syntax may be deferred.

### 7.3 Functions and closures --- required

Support function declarations, function expressions, arrow functions, recursion, first-class functions, positional parameters, missing arguments as undefined, extra arguments, and ordinary returns. Support lexical capture by reference, shared mutable environments, escaping closures, nested closures, and lexical `this` for arrows where applicable. Support ordinary method calls with correct receiver binding in strict mode. Defer constructors, generators, `arguments`, rest/default parameters, and complex parameter patterns until explicitly implemented and tested. Do not accidentally accept unsupported syntax through the parser.

Compile every function body to native code. Represent a callable with a native entry point, environment reference, and metadata. Define a uniform calling convention for dynamic calls, including receiver and argument count. Do not rely on a stack frame remaining alive after its function returns.

### 7.4 Strings --- required

Represent strings as UTF-16 code units or an equivalent representation preserving all observable UTF-16 behavior, including lone surrogates. Implement length, indexed access, concatenation, equality, comparison, and selected methods: slice, substring, includes, indexOf, charAt, charCodeAt. Test non-ASCII text, surrogate pairs, empty strings, and out-of-range indexes. Locale-sensitive operations, regular expressions, normalization, and Intl are deferred. Console output encoding is a host policy and must be documented separately.

### 7.5 Arrays --- required

Implement array literals, indexed reads/writes, length semantics, sparse holes, out-of-range reads, push, pop, slice, join, and basic iteration using classic loops. Distinguish holes from explicit undefined, and preserve length changes and canonical array-index rules. Arrays are objects, not merely Rust vectors exposed to JS. Add map, filter, and forEach after callback and exception semantics are stable. Defer typed arrays, exotic species behavior requiring unsupported constructors, and advanced iterator protocols. If an operation encounters a deferred semantic case, diagnose it rather than return an incorrect result.

### 7.6 Objects --- required

Implement object literals, own string-keyed data properties, computed keys, property reads/writes, method calls, reference identity, aliasing, and ordinary prototype lookup. Provide minimal Object.prototype and Array.prototype behavior needed by the supported subset, plus Object.keys with correct key ordering and Object.create/getPrototypeOf where feasible. Implement property key coercion and the special object-literal `__proto__` form or explicitly reject it. Define supported property attributes and respect inherited writes and non-writable properties where exposed. Defer user-defined accessors, Proxy, advanced descriptors, classes, `new`, and prototype mutation APIs until their semantics are implemented. Do not silently replace JavaScript objects with statically shaped structs.

### 7.7 Errors and exceptions --- required prerequisite for async

Support `throw`, `try/catch/finally`, and basic Error, TypeError, ReferenceError, and RangeError objects. Preserve abrupt completions across calls and finally blocks, including return/break/continue. Use explicit completion/result propagation in the ABI initially; do not unwind Rust panics through generated frames. Runtime language errors are not compiler bugs. Uncaught exceptions produce a documented nonzero exit status. Unsupported-feature failures are distinguishable from ordinary JS exceptions and must not masquerade as spec-compliant errors.

### 7.8 Promises and async/await --- required, bounded

Implement single-threaded Promise state (pending, fulfilled, rejected), constructor executor, resolve/reject functions, Promise.resolve/reject, then/catch, and async functions with await. Support chaining, rejection propagation, resolution adoption, self-resolution rejection, thenable assimilation for supported ordinary objects, and asynchronous reaction scheduling even for already-settled promises. Executors run synchronously; reactions run as queued jobs. Async functions always return a promise, execute synchronously until suspension, and resume via queued jobs. Handle thrown exceptions and try/catch/finally across await. Promise.all and finally are stretch goals; species customization, subclassing, top-level await, async generators, cancellation, and general host I/O are deferred.

Lower async functions into native resumable state machines with heap-allocated continuation frames. Each state resumes through a compiled native entry point; no bytecode interpreter. Store live locals, captures, pending completions, and continuation state across suspension. Integrate all continuation frames and queued jobs with GC. The host drains the FIFO microtask queue after the entry script completes and continues until the queue is empty. Define deterministic handling of unhandled rejections and pending promises without jobs. No real network or filesystem event loop is required for v0.1. Do not confuse Promise concurrency with OS threads or parallel execution.

## 8. Runtime architecture

### 8.1 Value representation and ABI

Start with a simple tagged representation, for example a fixed-layout tag and 64-bit payload. Specify exact size, alignment, tag values, payload encoding, and ownership. Use `repr(C)` or explicit scalar ABI parameters; verify layout and calling conventions on the target. Do not expose Rust enum, String, Vec, or trait object layouts across the generated-code boundary. Use opaque heap handles or stable pointers for managed values. Number payloads preserve binary64 bits. Keep ABI versioned and test generated calls against Rust implementations. NaN boxing is deferred until profiling justifies it.

### 8.2 Heap and garbage collection

Implement a single-threaded, non-moving, stop-the-world tracing mark-and-sweep collector first. Use explicit object headers and trace descriptors for strings, arrays, objects, function environments, promise records, reactions, and async frames. Define roots: globals, active compiled frames, runtime temporary roots, queued jobs, and live continuation references. Use an explicit shadow stack or equivalent precise rooting strategy. Do not depend on conservative scanning of LLVM-optimized native stacks.

Define allocation and other GC safepoints. Any managed value live across a safepoint must be rooted, including compiler temporaries and values held by runtime helpers. Root publication must survive LLVM optimization. Implement scoped root guards on the runtime side and balanced root frames on every generated exit path. Collect cycles. Use an iterative marking worklist to avoid native stack overflow on deep object graphs. Include configurable allocation thresholds and stress mode that collects at every eligible allocation. Test unreachable cycles, live closures, nested calls, exceptions, pending promises, and suspended async functions. Avoid moving, generational, incremental, concurrent GC and finalizers for v0.1.

### 8.3 Host environment

Provide a minimal `console.log` host API and process exit policy. Define deterministic formatting for supported primitive output; object formatting is host-defined and not an ECMAScript guarantee. No DOM, npm compatibility, Node built-ins, fetch, filesystem APIs, timers, or sockets required. Keep host APIs separate from ECMAScript built-ins and the core runtime. A native executable is not a sandbox: document that untrusted programs should be run with OS-level isolation.

## 9. IR and optimization

Use explicit basic blocks, stable value and binding IDs, terminators, and a verifier. Prefer a straightforward CFG with temporaries and explicit local slots initially; LLVM can promote eligible slots to SSA. Model dynamic operations and their possible side effects, allocation, exceptions, and GC safepoints. Preserve source locations and evaluation order. Define closure creation, calls, runtime operations, and async suspension/resumption explicitly. Verify valid targets, definitions, terminators, representation consistency, and rooting invariants where possible.

Start with LLVM optimization and a small set of proven language-level passes: constant folding for safe primitive operations, unreachable-block elimination, and dead pure computations. Never remove operations that may throw, invoke user code, mutate state, or change observable ordering. Specialize numeric operations only when types are proven or guarded with a correct generic native fallback. No JIT or deoptimization engine is required. Compare optimized and unoptimized output against the same oracle. Avoid fast-math flags that break NaN or signed zero semantics.

## 10. CLI and diagnostics

Proposed commands:

``` sh
njc build main.js -o main
njc build main.js --release -o main
njc run main.js
njc check main.js
njc build main.js --emit ir
njc build main.js --emit llvm-ir
njc build main.js --emit obj
njc --version
```

`njc` (Native JavaScript Compiler) is the chosen CLI binary and shorthand name for NativeJS, avoiding conflicts with JavaScriptCore's `jsc` tooling. `check` validates syntax and supported features without linking. `run` compiles and launches the resulting executable, not an interpreter. Specify output paths, optimization levels, exit statuses, and temporary file cleanup. Diagnostics include source path, line/column, span, stable error code, and explanation. Distinguish syntax errors, unsupported features, link failures, internal compiler errors, and runtime exceptions. Never silently ignore unsupported AST nodes.

## 11. Verification strategy

-   Unit tests: coercion, values, strings, object semantics, binding resolution, IR verifier, ABI layouts, collector, and scheduler.
-   Integration tests: compile, link, run native executables and compare stdout, exit status, and relevant errors.
-   Differential tests: execute supported strict-mode fixtures in a pinned Node.js version and compare normalized observable results. Use deterministic inputs and avoid host-specific formatting or stack traces as equivalence criteria.
-   Test262: pin a revision; build a harness for supported features and required helpers. Track passed, failed, skipped, unsupported, and harness-error counts. Do not report skipped tests as passes or claim a whole-suite compliance percentage from a filtered subset. Handle negative tests and async completion explicitly.
-   GC stress tests: collect frequently, verify roots and cycles, test optimized builds and async continuations. Use sanitizer builds where supported, and Miri for compatible Rust-only components.
-   Fuzzing: parser adapter, lowering, IR verification, and bounded generated supported programs; save minimized regression cases. Enforce subprocess timeouts and memory limits.
-   Native verification: inspect ELF/object symbols and disassembly; confirm execution in an environment without Node or LLVM installed and confirm no embedded JS engine or AST/bytecode execution path.
-   Benchmarking: record compile time, executable size, runtime throughput, and peak memory for fixed examples. Compare against prior versions and optionally Node; no speed claims without reproducible measurements.

Every bug fix needs a regression test. Every feature needs positive, negative, edge-case, and interaction tests. Full coverage is mandatory under section 21; coverage is a signal, not proof of correctness, and must be backed by meaningful assertions and semantic tests. All selected release conformance tests and regression tests must pass in debug and release configurations.

## 12. Roadmap --- 24 weeks

  -----------------------------------------------------------------------------------------------------------------------------------------------------------------
  Weeks                   Work                                                             Exit gate
  ----------------------- ---------------------------------------------------------------- ------------------------------------------------------------------------
  1--2                    Toolchain spike, workspace, parser, ABI prototype, CLI, CI       Compile and run a native hello-world/arithmetic program; ADRs accepted

  3--5                    IR, scope analysis, primitive values, arithmetic, control flow   Native loops, functions, recursion; differential fixtures pass

  6--8                    Dynamic operations, strings, errors, runtime ABI                 Coercion and exception tests pass; no silent fallback

  9--11                   Heap, GC, arrays, objects, prototype lookup                      GC stress tests pass; object identity and sparse-array fixtures pass

  12--14                  Closures, environments, method calls, captured loop bindings     Escaping/shared closures survive collection; synchronous feature gate

  15--16                  Integration, Test262 harness, correctness fixes, profiling       Usable synchronous alpha; freeze new synchronous features

  17--19                  Promise resolution and job queue                                 Chaining, adoption, thenables, rejection and FIFO tests pass

  20--22                  Async lowering, continuation frames, exception integration       Multiple awaits, nested async calls, rejection and GC stress pass

  23--24                  Stabilization, documentation, packaging, release audit           Acceptance suite, native verification, documented compatibility matrix
  -----------------------------------------------------------------------------------------------------------------------------------------------------------------

Design rooting, exception propagation, and closure-compatible ABI in weeks 1--2 even though their full implementations land later. Reserve the final two weeks for stabilization; if milestones slip, cut stretch goals first. At week 16, reassess async feasibility. If async semantics cannot be completed safely, ship a synchronous experimental alpha and label async as incomplete rather than misrepresenting the release. The six-month target assumes regular focused development and substantial AI assistance; it is not an estimate for full-time production engine engineering.

## 13. CI and engineering standards

Use GitHub Actions for formatting, Clippy, workspace tests, native integration tests, and a pinned conformance subset. Test debug and optimized generated binaries. Cache dependencies by toolchain and lockfile; pin action versions and use minimal permissions. Run extended fuzzing and stress tests separately from quick PR checks. Require green checks before merging. Use release tags for intentional experimental releases; publish reproducible build instructions and checksums for binaries. Do not automatically publish every merge to main as a stable release.

Document public APIs, invariants, safety contracts, and ABI functions with Rustdoc. Every unsafe block needs a specific safety justification. Prefer small modules, typed IDs, explicit errors, and narrowly scoped unsafe code. Do not suppress warnings or weaken tests to make CI pass. Keep Cargo.lock and toolchain setup instructions in version control. Track third-party licenses and choose a project license explicitly before public distribution.

## 14. Instructions for AI coding agents

This file is the project charter. Read it, the compatibility matrix, relevant ADRs, runtime ABI documentation, and existing tests before modifying code. Treat the ECMAScript specification as authoritative for language behavior. If requirements conflict, surface the conflict and propose a decision rather than silently changing the architecture.

For each task: identify the feature and acceptance tests; inspect existing implementation; propose a bounded change; implement the smallest coherent vertical slice; run relevant tests; update documentation and feature status; report remaining limitations and exact verification performed. Never claim tests ran if they did not. Never invent benchmark or conformance results. Do not rewrite unrelated subsystems to make a local task easier.

Parallel agents may work on independent components after shared interfaces are agreed. Assign one owner for ABI, GC rooting, IR schema, and scheduler changes. Coordinate cross-cutting modifications before editing; do not let multiple agents independently define value layouts or calling conventions. Use separate branches or worktrees and review integration changes. Any ABI change must update generated-code callers, runtime, verifier, documentation, and tests together.

Use ADRs for decisions affecting language scope, representation, GC, ABI, backend, error propagation, and async scheduling. An ADR records context, alternatives, decision, consequences, migration, and tests. Do not expand scope merely because an AI agent can generate code quickly. Generated code is untrusted until reviewed and verified. Avoid adding dependencies without explaining their purpose and license implications.

## 15. Explicit non-goals

Full ECMAScript compliance; arbitrary eval and Function constructor; runtime compilation/JIT; browser APIs; Node/npm compatibility; TypeScript; JSX; WebAssembly; multithreaded JS; SharedArrayBuffer and Atomics; Proxy; Symbol and BigInt; regex and Intl; classes and general constructor semantics; complete standard library; debugger; package manager; production security guarantees; outperforming mature engines. Some can be future projects, but none are release blockers for the defined subset.

## 16. Definition of done

A feature is done only when its supported semantics are specified, implementation is native or runtime-backed as appropriate, unsupported cases are diagnosed, unit and end-to-end tests pass, differential tests agree where applicable, GC and exception interactions are covered, and documentation is updated. A milestone is done only when its exit gate and the full-coverage policy in section 21 pass. A release is done only when all required acceptance tests pass, a clean checkout builds reproducibly using documented dependencies, native executables run without a JS engine, known limitations are published, and no known critical memory-safety or correctness defect remains in the supported subset.

## 17. First tasks

1.  Create workspace, toolchain lock, CI, and compatibility matrix.
2.  Write ADRs for strict-script scope, LLVM backend, value ABI, explicit completion propagation, precise GC roots, and async continuation design.
3.  Prove parser-to-LLVM-to-ELF pipeline with a tiny arithmetic program and runtime print call.
4.  Add the native execution and Node differential harness before expanding syntax.
5.  Implement and verify one vertical slice at a time; update the roadmap with measured progress.

## 18. Final guiding rule

Build a small, correct native JavaScript compiler before building a large one. Preserve JavaScript behavior, make limitations explicit, and let tests---not generated code volume---measure progress.

## 19. Development playbook: execution rules

This section expands the roadmap in section 12; it does not authorize implementation of later milestones. Calendar weeks are planning windows, not permission to skip gates. Week 1 starts when the repository is initialized. Maintain `docs/progress.md` with current week, active milestone, completed acceptance evidence, blockers, deferred work, and next authorized tasks. Update it after every integrated work batch. Never mark a milestone complete based on elapsed time or generated code volume.

### 19.1 Work in bounded batches

Each agent invocation should target one issue or a small coherent set of issues within the active milestone. The coordinator must identify prerequisites, affected interfaces, expected tests, file ownership, and merge order before assigning implementation. Research for the next milestone may overlap current work, but must not introduce production changes for that milestone. Do not scaffold every future subsystem with empty traits, fake implementations, or speculative abstractions. Add only interfaces justified by a documented dependency or architectural invariant.

Use this cycle for every feature:

1. Research normative behavior and relevant implementation constraints.
2. Record a short design note and supported/unsupported boundary; obtain review for cross-cutting decisions.
3. Enumerate positive, negative, boundary, interaction, and failure-path tests. Write failing tests first where practical; establish that they fail for the intended reason.
4. Implement the smallest complete vertical slice, including diagnostics and runtime behavior.
5. Run focused unit tests, native integration tests, differential tests, and coverage checks; inspect uncovered branches.
6. Review correctness, safety, ABI, and scope; integrate only after required checks pass.
7. Update compatibility, architecture, progress, and regression fixtures. Stop and report before starting unrelated work.

If a prerequisite is missing, open a blocker and return to it. Do not bypass it with an interpreter, host-language semantics, or a fake runtime. Keep main buildable; unfinished work remains on isolated branches. If a feature requires a change to the charter, request maintainer approval rather than silently narrowing semantics.

### 19.2 Research before implementation

Maintain research notes in `docs/research/`, organized by milestone. Each note records pinned source revisions, relevant specification algorithms, observable edge cases, representation options, rejected alternatives, dependency/toolchain constraints, test plan, and unresolved questions. Prefer the ECMAScript specification, Test262, LLVM language reference and ABI documentation, Oxc documentation/source, Rust reference and official tool documentation. Existing engines and compiler papers may inform design but are not normative. Do not copy implementation code without license review. AI-generated summaries are hypotheses until verified against primary sources or experiments.

Research is complete when the team can explain the proposed behavior, demonstrate any risky assumption in a small reproducible spike, and identify the tests that would falsify the design. A spike is disposable unless reviewed as production code. Record actual command output and version information, not imagined results. Research tasks may be delegated independently; final design decisions have one owner.

### 19.3 Swarm orchestration (Antigravity or equivalent)

Use Swarm as a coordination mechanism, not as permission to launch the entire roadmap. The following roles are logical assignments, not assumptions about particular Antigravity commands or capabilities. If isolated worktrees or concurrent agents are unavailable, perform the same roles sequentially.

- Coordinator/integrator: owns milestone scope, task dependency graph, shared interfaces, integration order and final gate report. One integrator per batch.
- Research agent: studies spec and implementation constraints; delivers notes and test vectors, not unsolicited production rewrites.
- Compiler agent: owns frontend, semantic analysis, lowering or codegen files assigned to the batch.
- Runtime agent: owns assigned runtime modules and safety invariants.
- Verification agent: independently authors oracle fixtures, negative tests, coverage checks and regression tests; does not weaken assertions to accommodate implementation.
- Reviewer: reviews semantics, unsafe code, ABI and GC invariants, test quality and integration evidence. May be a separate pass by the coordinator if agent capacity is limited.

Prefer two to four active implementation/research agents initially. Increase concurrency only when work is demonstrably independent. Before dispatch, freeze the relevant interface contract and assign exclusive file/module ownership. Shared ABI, IR schema, GC root protocol, exception representation, scheduler and workspace dependency changes require a single designated owner. Other agents consume the approved contract or submit proposed changes; they do not independently edit it. Tests can be developed against a contract while implementation proceeds. Avoid parallel changes to lockfiles, shared fixtures, and CI configuration unless explicitly coordinated.

Task handoff template:

```text
Task ID / milestone:
Objective and explicit non-goals:
Prerequisites and accepted ADRs:
Owned files / forbidden files:
Inputs, outputs and interface contract:
Spec references and edge cases:
Required tests and coverage:
Dependencies / merge order:
Deliverables and verification commands:
Stop condition / unresolved questions:
```

Each worker returns a diff or branch, changed files, design decisions, commands actually executed, test/coverage evidence, risks and blockers. The coordinator reviews changes, merges in dependency order, reruns the combined suite from a clean checkout, and checks for interactions that individual branches could not exercise. Never treat multiple green branches as proof that their combination works. Do not let agents recursively spawn unbounded work. Pause the batch when an architectural conflict, failing prerequisite, or memory-safety issue appears.

## 20. Detailed 24-week guidance map

The roadmap below is the default sequence. Each week includes research, implementation and verification; testing is not a final phase. Tasks listed as parallel are candidates only after their dependencies and contracts are ready. Reserve capacity every week for review and regressions. All gates inherit the coverage policy in section 21.

### Month 1 — Foundations and native execution

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 1 | Rust/LLVM/Oxc version compatibility; SysV ABI; ELF/linker; strict-script semantics; coverage tooling | Workspace, pinned toolchain, CI, ADRs, minimal native object/link spike | Toolchain spike and independent test harness research; prove clean build and native executable without JS engine |
| 2 | Value layout, completion ABI, GC safepoints, future closure and async frame needs | Parser adapter, diagnostics, minimal IR/verifier, ABI prototype, CLI compile/run path | Diagnostics and fixture runner can proceed after span/CLI contracts; native arithmetic and print smoke test |
| 3 | Declaration instantiation, scope, TDZ, evaluation order | Binding IDs, local slots, primitive literals, declarations, assignment, initial numeric operations | Spec fixtures and runtime numeric tests in parallel; shadowing and TDZ cases pass |
| 4 | CFG terminators, truthiness, short circuit, loop semantics | Branches, loops, break/continue, conditional expressions, verifier checks | CFG negative tests and CLI tests independently; native control-flow suite passes |

Month gate: clean checkout produces native arithmetic/control-flow programs, with actionable errors for unsupported constructs. Function and recursion gate follows in week 5. No heap-heavy features yet. Validate coverage tooling on actual workspace code before expanding.

### Month 2 — Functions, dynamic semantics and exceptions

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 5 | Function instantiation, call evaluation, receiver/arity ABI, recursion | Native function declarations, calls, returns, recursion and missing/extra argument handling | Call ABI tests and scope fixtures; recursion and argument tests pass |
| 6 | ToPrimitive, ToNumber, ToBoolean, equality, NaN, signed zero | Tagged dynamic values, primitive coercion and comparisons, generic native runtime dispatch | Independent coercion oracle fixtures; differential numeric edge cases pass |
| 7 | UTF-16 semantics, literal decoding, string methods, number formatting | Strings and basic string operations, initial managed allocation interface | String fixtures and formatting tests; Unicode and surrogate cases pass |
| 8 | Abrupt completion, catch/finally, runtime errors, unsupported-feature boundaries | Explicit completion propagation, throw/catch/finally, basic error objects | Error fixture authoring and ABI review; nested completion tests pass |

Month gate: native synchronous functions and dynamic primitive operations agree with the oracle. Any temporary allocation strategy must be documented, bounded in scope and replaced before managed-runtime completion; never claim GC support prematurely. Preserve the rooting contract from the beginning.

### Month 3 — Managed heap, arrays and objects

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 9 | Tracing GC, root lifetimes, LLVM optimization effects, object headers | Non-moving mark/sweep heap, shadow stack, root guards, stress collection | Heap tests and generated-root audit; live roots and unreachable cycles verified |
| 10 | Array index canonicalization, holes, length mutation, inherited access | Array storage and supported indexed operations/methods | Array oracle fixtures while runtime implements; sparse arrays and GC stress pass |
| 11 | Property key coercion, descriptors, ordering, prototype lookup | Objects, identity, aliasing, prototype lookup, supported built-ins | Object fixtures and heap trace tests; object/array graph collection passes |
| 12 | Closure conversion, shared cells, escaping environments, function objects | Environment representation and capture analysis; initial closure lowering | Capture analysis and environment tests in parallel after ABI agreement; escaping closures pass |

Month gate: managed heap is exercised through generated native code, not only Rust unit tests. All allocation paths and existing heap references participate in tracing. If GC invariants are unresolved, stop object/closure expansion and fix them.

### Month 4 — Synchronous alpha and stabilization

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 13 | Lexical this, method receivers, shared mutable captures | Function expressions, arrows, method calls, nested/shared closures | Receiver and closure differential fixtures; GC stress on escaped captures |
| 14 | Per-iteration environments, callback ordering, exception interactions | Captured loop bindings, supported array callbacks, remaining required synchronous behavior | Independent interaction tests; synchronous feature gate passes |
| 15 | Test262 metadata, harness helpers, negative cases, optimization legality | Pinned conformance harness, conservative optimization passes, regression fixes | Harness and optimizer work independently after IR freeze; optimized/unoptimized equivalence |
| 16 | Review actual defect rate, coverage, native verification and async feasibility | Synchronous alpha packaging, compatibility audit, freeze synchronous feature expansion | Independent release audit and async research; clean synchronous acceptance suite |

Month gate: a usable synchronous alpha, with supported semantics documented and all selected release tests passing. Reassess remaining capacity before committing to async. Stretch goals such as modules, switch or extra built-ins must not displace core correctness.

### Month 5 — Promise runtime and async design

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 17 | Promise capabilities, executor behavior, resolving functions, FIFO jobs | Promise records, resolving functions, minimal supported constructor path, job queue | Scheduler tests and promise state fixtures; synchronous executor/asynchronous reaction distinction |
| 18 | Resolution adoption, thenable assimilation, self-resolution, once-only settlement | Resolve/reject, chaining, then/catch, adoption and rejection propagation | Independent thenable and ordering fixtures; rejection and adoption tests pass |
| 19 | Host rejection policy, queue roots, pending promises, job exceptions | Scheduler/GC integration, host draining, deterministic rejection policy | GC stress and differential microtask fixtures; queue and reaction roots verified |
| 20 | Async function evaluation, suspension, live locals, exceptional continuations | Approved state-machine IR and frame ABI; initial async lowering and single await | Frame ABI owner coordinates compiler/runtime; immediate return and one suspension pass |

Month gate: Promise semantics work independently of async syntax. The Promise constructor is a narrowly supported exception to the general deferral of `new`; document and test that boundary. Do not implement await as a blocking wait or execute callbacks synchronously to simplify the scheduler.

### Month 6 — Async integration and release

| Week | Research first | Build | Parallel work and exit evidence |
|---|---|---|---|
| 21 | Multiple suspensions, nested async calls, rejection and finally across await | Native continuation states, live local restoration, completion propagation | Async oracle fixtures and frame tracing tests; multiple awaits and nested calls pass |
| 22 | Lifetime of suspended frames, queue exhaustion, optimization interactions | Finish required async semantics, GC integration, cross-feature regression fixes | Independent stress and native-code audit; full illustrative acceptance program passes |
| 23 | Release risk review, reproducible builds, coverage and conformance gaps | Bug fixes only, documentation, packaging, benchmark baseline | Release audit, compatibility review and clean-environment verification |
| 24 | Final acceptance evidence and known limitations | Release candidate, final regression fixes, tag and checksums after approval | Independent verification of clean build, all gates and native execution; release report |

Final gate: all required features meet section 16 and section 21. If async is not ready, release only a clearly labeled synchronous alpha with maintainer approval; do not label incomplete async as supported or silently relax the release gate.

### 20.1 Dependency map and replanning

```text
Toolchain + ABI + test harness
  -> parser + diagnostics + IR verifier
  -> scope + primitives + control flow
  -> functions + dynamic operations + strings + completions
  -> precise roots + tracing heap
  -> arrays + objects + environments
  -> closures + method calls + synchronous alpha
  -> promise records + FIFO jobs + resolution
  -> async frame ABI + native continuation lowering
  -> cross-feature verification + release
```

This is a dependency guide, not a claim that every item must be serialized. Research, fixture generation, diagnostics and isolated tests can overlap. The compiler/runtime boundary must be agreed before dependent implementation. GC design and exception/closure ABI research start in week 1 even though full implementation comes later. Replan at each monthly gate using actual throughput. Cut stretch goals first, then adjust dates or release scope explicitly. Do not compensate for delay by skipping research, tests, review, or stabilization.

## 21. Mandatory full-coverage and test-first policy

This section strengthens section 11. The target is **100% coverage of first-party testable production code**, not merely a high aggregate percentage. Require 100% line, function and region coverage, and 100% branch coverage wherever the selected instrumentation supports reliable branch measurement. Report each metric separately per crate and for the workspace. Never round 99.99% to 100%. Coverage is necessary, not sufficient: execution without meaningful assertions is not verification.

### 21.1 Scope and tooling

Include compiler crates, runtime, ABI helpers, CLI, diagnostics, optimizers and first-party test harness logic. Exclude third-party dependency source and test fixture source from production-code denominators. Test the harness itself. Prefer cargo-llvm-cov and compatible LLVM coverage tooling; verify exact versions, feature flags and branch support in week 1. Do not invent unsupported command flags or report branch coverage when it is unavailable. Keep a versioned coverage script and machine-readable reports. Instrument native runtime artifacts as well as Rust test binaries where feasible; verify profile collection from generated executable subprocesses. LLVM-generated machine code is not automatically measured by Rust source coverage: separately test generated control-flow paths and semantic outcomes through native execution fixtures. Never equate Rust coverage with ECMAScript conformance.

Use a separate unit-test coverage report and a combined unit/integration report. Aim for full unit coverage of isolated logic; exercise genuinely process-dependent paths through integration tests and record why unit isolation is inappropriate. Combined production coverage is the hard release gate. If a metric or target cannot be instrumented reliably, record the limitation, alternative verification, owner and remediation plan; do not claim full measured coverage for it. Exclusions require explicit maintainer approval, narrow source ranges, rationale and compensating tests. No blanket crate exclusions, arbitrary ignore annotations, or removing difficult branches to satisfy a report.

### 21.2 Test architecture and required categories

- Unit tests: every public behavior and internal decision path, including error returns, invalid inputs, boundary values, and invariant checks. Prefer deterministic small fixtures and meaningful assertions.
- IR/verifier tests: valid and invalid blocks, missing terminators, invalid IDs, type/layout mismatches, exceptional edges, safepoint and root invariants.
- Native integration: compile/link/execute in isolated temporary directories; assert exit status, output, diagnostics, and relevant side effects. Exercise debug and optimized generated code.
- Differential tests: compare supported behavior with pinned Node.js; include coercion, ordering, exceptions, object identity, closure mutation and async scheduling. Normalize only documented host differences.
- Conformance: pin Test262 revision and selected manifest; track all failures and skips. Unsupported features receive explicit negative tests; never silently delete a failing supported case.
- Property tests and fuzzing: bounded valid and invalid input generation, verifier invariants, runtime operations and semantic differential checks; retain minimized regressions and deterministic seeds.
- GC/unsafe tests: stress collection at safepoints, deep graphs, cycles, root lifetimes, exceptions, closures and suspended async frames; use Miri for compatible Rust-only code and sanitizers where supported.
- Mutation testing: periodically mutate critical pure logic and verify tests detect incorrect results; prioritize coercion, IR verification, collector marking, completion propagation and promise settlement. Track surviving mutants and investigate equivalent mutants rather than chasing an arbitrary score.

For each feature maintain a test matrix mapping supported specification behavior to unit, native, differential and conformance cases as applicable. Include interactions with previously implemented features. Examples: string coercion inside an object property key; closure captured by a promise reaction during GC; finally overriding a return; NaN and signed zero under optimization. Test failures must be actionable and reproducible. Avoid brittle snapshots of irrelevant LLVM IR formatting or host-specific addresses.

### 21.3 Coverage gates and CI

From week 1, establish coverage baseline and gate new production code. Every PR must pass formatting, linting, unit tests, focused integration tests, coverage checks and the supported conformance subset appropriate to the active milestone. Require no uncovered new testable production code and no coverage regression in any crate. Before milestone completion require the full workspace suite, full combined coverage gate, optimized native execution and relevant stress checks. Run extended fuzzing, mutation and sanitizer suites on a scheduled or dedicated CI job; critical findings block release. Keep logs and coverage artifacts available for review.

If tooling is temporarily broken, the milestone remains blocked until coverage is restored or a specific limitation is approved and documented. Do not disable CI, weaken assertions, add dummy calls, mock away the behavior under test, or modify expected results merely to make tests pass. Refactor hard-to-test code into explicit interfaces and pure logic where appropriate, without compromising architecture. Use fault injection for realistic allocation, linker, filesystem and process failures where safe and practical.

There is no mandatory test-to-production line ratio: expect substantial test code, potentially more than implementation code, but judge quality by behavioral coverage, regression detection and maintainability rather than volume. Every bug fix must include a regression test that fails before the fix when reproducible. A feature with 100% source coverage but failing semantic tests is incomplete.

## 22. Coordinator checkpoint and stopping protocol

At the end of each batch, report active milestone, tasks completed, changed interfaces, exact commands and outcomes, coverage by crate/metric, conformance counts, unresolved risks, and the next bounded batch. Separate verified results from planned work. Record whether the milestone gate passed, failed or remains unmeasured. Do not automatically proceed into a new milestone just because the current task finished; present the gate evidence and wait for maintainer authorization or an explicitly authorized milestone-level workflow. A request to implement one milestone does not authorize the entire 24-week plan.

At the end of each month, compare planned and actual scope, review architecture decisions, coverage gaps, safety defects, and remaining capacity. Maintain a prioritized backlog with required, stretch and deferred labels. Keep release claims aligned with measured results. The project is successful when it produces correct native executables for its documented subset, not when the agents have generated the maximum possible amount of code.
