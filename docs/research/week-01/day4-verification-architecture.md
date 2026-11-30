# Week 1 Day 4 Research: Verification Architecture, Harness Execution, and Conformance Strategy

Recorded 2026-11-30 on the development host (`dev` branch, Linux x86-64).
This note builds directly on — without duplicating — the verified facts and
decisions in:

- [`docs/research/week-01/strict-scope-and-test262.md`](strict-scope-and-test262.md)
  (Oxc `SourceType::script()`, directive prologues, Node `v26.13.1` host
  behavior, Test262 frontmatter semantics)
- [`docs/research/week-01/coverage-and-ci.md`](coverage-and-ci.md)
  (`cargo-llvm-cov 0.9.2`, `--branch` nightly requirement, subprocess
  `LLVM_PROFILE_FILE` propagation, CI gaps)
- [`docs/adr/0002-strict-script-scope-and-conformance.md`](../../adr/0002-strict-script-scope-and-conformance.md)
  and [`docs/adr/0003-llvm-backend-and-elf-linking.md`](../../adr/0003-llvm-backend-and-elf-linking.md)

References: `GOAL.md` §2, §7, §11, §19.2, §21.

---

## 1. Native compiler testing methodologies & LLVM testing patterns

A native AOT compiler cannot rely on a single testing layer because bugs occur
at distinct representation boundaries (Rust compiler internals, language IR,
LLVM IR, ELF/ABI emission, runtime memory management, and observable ECMAScript
semantics). `njc` adopts a five-layer verification pyramid modeled on mature
LLVM-based compilers (`rustc`, `clang`, LLVM `lit`/`FileCheck`):

| Layer | Target boundary | Primary mechanism in `njc` | What it catches that other layers miss |
|---|---|---|---|
| **1. Rust unit tests** | Compiler crates, runtime helpers, test harness itself | `#[cfg(test)]` + `cargo test` + `cargo-llvm-cov` (100.00% raw line/function/region) | Edge cases in error formatting, parser/AST rejection, coercion math, harness timeout/cleanup logic, unreachable-code diagnostics |
| **2. IR verification** | Custom language IR (`njc-ir`) & LLVM IR (`njc-codegen`) | Custom IR verifier + `Module::verify()` + `PassBuilderOptions::set_verify_each(true)` (ADR 0003) | Malformed CFG terminators, SSA/type mismatches, invalid ABI call signatures, pass-introduced IR corruption before object emission |
| **3. Object & ELF inspection** | Emitted `.o` relocatable objects & linked native executables | `njc-test-harness::artifacts` (`readelf -h`, `file`, `nm -n --defined-only`, `readelf -d`) | Wrong ELF class/machine (`ELF64`/`X86-64`), missing PIC/PIE (`REL`/`DYN`), missing exported symbols, or forbidden JS-engine / LLVM `DT_NEEDED` dynamic library linkage (`GOAL.md` §2, §11) without invoking the dynamic loader |
| **4. End-to-end & differential tests** | Observable behavior of native binaries (debug & `--release`) | `njc-test-harness::runner` + `fixture` + `NodeOracle` (pinned `v26.13.1`) | Miscompilations, LLVM optimization regressions (`O0` vs `O2`), evaluation-order bugs, NaN/`-0` deviations, runtime exit-status mismatches |
| **5. Conformance & stress** | Normative ECMA-262 2026 subset & GC/memory invariants | Pinned `tc39/test262` runner, GC stress-collect mode, Miri/ASan/UBSan | Subtle spec corner cases, cycle collection bugs, root-lifetime errors across safepoints |

**Key LLVM testing invariant (`GOAL.md` §21.1):** Rust source coverage
(`cargo-llvm-cov`) measures compiler and harness Rust code only; it **never**
measures the x86-64 machine code emitted by LLVM. Layers 2–5 are mandatory to
verify generated code paths and debug-vs-release equivalence.

---

## 2. Subprocess execution, pipe draining, and process-group timeout cleanup

Compiler integration and differential tests spawn external processes (`clang`,
`readelf`, `nm`, `file`, `node`, and compiled native executables). Naive
`std::process::Command::output()` has two classic failure modes in compiler
harnesses:

1. **No timeout support:** A miscompiled infinite loop or runaway JS fixture
   hangs CI indefinitely.
2. **Pipe buffer deadlock & orphan descendants:** Reading `stdout` sequentially
   before `stderr` deadlocks if the child fills the 64 KiB Linux pipe buffer on
   `stderr` while blocked on `write()`. Even when `child.kill()` is called on
   timeout, any grandchild spawned by the child survives as an orphan holding
   open stdout/stderr pipe descriptors, causing parent reads to block forever.

`crates/test-harness/src/runner.rs` solves all three without a single `unsafe`
block and without shell interpolation:

- **Direct `execve` invocation:** `Command::new(&config.program)` passes
  arguments as discrete `argv` strings — never via `sh -c`.
- **Environment isolation (`EnvMode::Clean` vs `EnvMode::Inherit`):** Native
  generated executables run under `EnvMode::Clean` (`env_clear()`) so they
  cannot accidentally depend on `PATH`, `NODE_PATH`, `LLVM_*`, or host locale
  settings. Host developer tools (`node`, `readelf`, `nm`, `file`) use
  `EnvMode::Inherit` so `PATH`-based resolution (including `nvm`) works.
  *(Note for Week 2+: when `CARGO_LLVM_COV=1`, clean-env runs of
  coverage-instrumented runtime executables must explicitly forward
  `LLVM_PROFILE_FILE` per `coverage-and-ci.md` §1.3.)*
- **Dedicated process group (`process_group(0)`):**
  `std::os::unix::process::CommandExt::process_group(0)` places each child into
  a new process group whose PGID equals the child PID (safe in Rust std; zero
  `unsafe`).
- **Concurrent pipe draining:** `stdout` and `stderr` are piped and drained
  simultaneously on two `std::thread::scope` reader threads while the main
  thread polls `child.try_wait()` against `config.timeout`.
- **Full process-group termination on timeout and early exit:** When
  `config.timeout` elapses, the harness sends `SIGKILL` to the entire process
  group (`kill -KILL -<pid>`) in addition to `child.kill()` and `child.wait()`.
  Similarly, when the direct child exits normally (`try_wait` returns
  `Ok(Some(_))`), `kill -KILL -<pid>` is sent before joining the reader threads
  so a lingering same-PGID descendant retaining stdout/stderr pipes cannot hang
  the harness past `config.timeout`.
  *(Known POSIX limitation: a descendant that explicitly leaves the child's
  process group via `setsid()` or `setpgid()` cannot be terminated by
  `kill -KILL -<pid>`; if it retains open stdout/stderr pipe descriptors,
  reader-thread joins will wait until those descriptors close.)*

---

## 3. Fixture conventions and future JS compiler integration

To decouple test authoring from compiler internals (`GOAL.md` §19.3), Day 4
establishes a minimal, human-readable fixture specification format in
`crates/test-harness/src/fixture.rs` (`FixtureSpec`, `ExpectedOutcome`):

- **Declarative headers:** Fixture files carry structured metadata directives
  for expected exit code (`expected_exit`) or compile-time error
  (`expect_compile_error` / `expected_diagnostic`), exact `stdout` and `stderr`
  output assertions, timeout, optimization levels, and oracle mode, separated
  cleanly from the fixture payload. (Signal expectations, `\r\n` normalization,
  and `stderr` substring matching will be added when Week 2+ differential
  fixtures require them.)
- **Current Day 4 scope (strictly pre-JS):** Day 4 validates the harness
  pipeline against **minimal LLVM IR / native ELF spike fixtures** produced by
  `njc-codegen` — **not** JavaScript source compilation (frontend, semantics,
  IR, lowering, and runtime begin in Week 2+).
- **Week 2+ JS integration path:** Once `njc build` compiles strict-mode `.js`
  programs, the same `TestWorkspace`, `run_executable`, `inspect_native_executable`,
  and `verify_outcome` primitives will drive `tests/integration/` (debug and
  `--release` native binaries) and `tests/differential/` (comparing native
  `ExecOutcome` against `NodeOracle::run_strict_script`). No harness rewrite
  will be needed.

---

## 4. Node.js oracle pinning, `vm.runInNewContext`, and normalization boundaries

Building on `ADR 0002` and `strict-scope-and-test262.md` §1.1 & §2.3, Day 4
implements the minimal oracle adapter in `crates/test-harness/src/oracle.rs`:

- **Version pinning (`v26.13.1`):** `NodeOracle::verify_version()` runs
  `node --version` (inherited env, bounded timeout), parses `major.minor.patch`
  via `parse_node_version()`, and fails with `HarnessError::OracleVersionMismatch`
  if `expected_version` does not match exactly.
- **Deterministic `Script` sandbox (`vm.runInNewContext`):**
  `NodeOracle::run_strict_script(script)` invokes:
  ```text
  node -e <VM_SCRIPT_WRAPPER> -- <script>
  ```
  with `NO_COLOR=1` and zero shell interpolation. Because `<script>` is passed
  after `--` as `process.argv[1]`, scripts beginning with `-` or containing
  quotes/newlines are transmitted verbatim. Inside `vm.runInNewContext(script, sandbox, { filename: '<oracle>' })`:
  - `this === globalThis` is `true` and top-level `return` is a `SyntaxError`
    (true ECMA-262 `Script` goal, not CommonJS).
  - Node host globals (`module`, `require`, `exports`, `process`, `Buffer`) are
    absent (`typeof ... === "undefined"`).
  - `sandbox.console.log` formats arguments via `String(v)` joined by `' '` +
    `'\n'`, eliminating Node `util.inspect` color codes and aligning `-0` output
    with ECMA-262 `ToString(-0) === "0"`.
- **Normalization boundaries (enforced when differential comparison lands in Week 3+):**
  - *Compared:* normalized `stdout` (`\r\n` -> `\n`), exit-status class (`0` vs
    nonzero), and uncaught ECMAScript error constructor name (`Error`,
    `TypeError`, `ReferenceError`, `RangeError`, `SyntaxError`).
  - *Excluded:* stack traces, source snippets, `Node.js vX.Y.Z` footers,
    engine-specific error message prose, and host-defined object inspection.
- **Non-negotiable boundary (`GOAL.md` §2):** `NodeOracle` lives exclusively in
  `njc-test-harness` and is **never** a dependency of `njc-cli`, `njc-codegen`,
  or `njc-runtime`.

---

## 5. Test262 reproducible acquisition, metadata filtering, and 5-bucket reporting

`strict-scope-and-test262.md` §2.4 specifies the frontmatter rules; this
section records the operational acquisition and harness architecture (to be
implemented in Week 15, or earlier once synchronous primitives stabilize):

1. **Reproducible acquisition (never vendor 40,000+ files in git):**
   - Pin an exact 40-character commit SHA of `tc39/test262` in
     `tests/conformance/test262.pin` alongside its expected archive SHA-256.
   - Fetch locally/in CI via a shallow commit checkout (`git init`,
     `git fetch --depth 1 <url> <sha>`, `git checkout FETCH_HEAD`) or pinned
     GitHub commit tarball into a gitignored cache directory
     (e.g., `target/test262/<sha>/`), cached in GitHub Actions by the pin file
     hash.
   - Only `tests/conformance/test262.pin`, the curated feature allowlist, and
     the expected-results manifest are committed to git.
2. **Metadata parsing & execution matrix (`/*--- ... ---*/`):**
   - Extract YAML frontmatter between `/*---` and `---*/` and parse `flags`,
     `negative` (`phase`, `type`), `features`, and `includes`.
   - **Strictness:** run `onlyStrict` and default scripts in strict mode only
     (prepending `"use strict";\n`); classify `noStrict` and `module` as
     `unsupported`; run `raw` unmodified (never silently prepending
     `"use strict";`).
   - **Feature filtering:** intersect `features` against `njc`'s explicit
     supported-feature allowlist; any test requiring a deferred feature
     (`BigInt`, `Symbol`, `Proxy`, `RegExp`, `class`, `Intl`, `TypedArray`,
     `SharedArrayBuffer`, `top-level-await`, etc.) is classified `unsupported`.
   - **Negative-test honesty:** a `negative.phase: parse` test passes **only**
     when `njc` emits a syntax or strict-mode early-error diagnostic — an
     `njc` "unsupported feature" diagnostic must **never** count as a pass.
     `negative.phase: runtime` requires clean compilation and a nonzero runtime
     exit matching `negative.type`.
   - **Async tests (`flags: [async]`):** inject `$DONE` / `doneprintHandle.js`
     once Promise/async milestones (Weeks 17–22) land; require
     `Test262:AsyncTestComplete` on stdout and exit `0`.
3. **Strict 5-bucket classification (`GOAL.md` §11, §21.2):**
   Every test in the pinned corpus/manifest maps to exactly one bucket:
   - `passed`: executed and matched expected positive or negative outcome.
   - `failed`: executed and produced a wrong outcome, unexpected diagnostic, or
     timeout.
   - `skipped`: explicitly excluded by a tracked, dated issue (never counted as
     `passed`).
   - `unsupported`: excluded by strict-script scope (`noStrict`, `module`),
     deferred `features`, or `negative.phase: resolution` (never counted as
     `passed`).
   - `harness-error`: malformed frontmatter, missing harness include, or runner
     infrastructure failure (fails CI immediately).

   Reports always emit all five raw integer counts plus the manifest
   denominator; a filtered subset pass rate is never presented as whole-suite
   ECMAScript compliance.

---

## 6. Property-based testing, fuzzing, and mutation testing roadmap

Per `GOAL.md` §11 and §19.1, advanced verification tools are planned explicitly
but **deferred until Week 2+ production compiler and runtime logic exists** so
we do not add speculative dependencies or empty harnesses in Week 1:

| Technique | Tooling candidate | Target crates & invariants | Planned activation |
|---|---|---|---|
| **Property-based testing** | `proptest` (dev-dependency only) | `njc-runtime` (IEEE-754 `ToNumber`/`ToString`, UTF-16 indexing/slicing, array index canonicalization), `njc-ir` (CFG/verifier invariants), `njc-optimize` (constant-folding equivalence against unoptimized IR) | Week 3+ (primitives & IR) and Week 6+ (coercion/strings) |
| **Coverage-guided fuzzing** | `cargo-fuzz` / `libFuzzer` (separate fuzz crate, scheduled/nightly CI job, bounded memory & timeout) | Parser adapter + strict-mode validator (`njc-frontend`), AST-to-IR lowering (`njc-lowering`), IR verifier (`njc-ir`), and grammar-bounded differential JS generator (`njc` vs `NodeOracle`); minimized crashers saved as permanent regression fixtures | Week 2+ (parser/frontend) expanding in Weeks 4–8 (lowering/codegen) |
| **Mutation testing** | `cargo-mutants` (periodic/scheduled audit, not blocking quick PRs) | `njc-frontend`, `njc-semantics`, `njc-ir` verifier, `njc-runtime` coercion/GC logic, and `njc-test-harness` assertions — verifies that 100% coverage is backed by strong assertions that actually kill semantic mutants (`GOAL.md` §21) | Week 4+ once non-trivial semantic branches exist |
| **Sanitizers & Miri** | `cargo miri test` (pure-Rust runtime/ABI logic), ASan/UBSan on generated + runtime binaries | `njc-runtime-abi`, `njc-runtime` (heap, mark-and-sweep GC, shadow stack, async continuation frames) | Week 8–9 (runtime ABI & managed heap) |

**Deferred status (Day 4):** None of `proptest`, `cargo-fuzz`, or
`cargo-mutants` is added to `Cargo.toml` in Week 1. Day 4 delivers the
executable harness foundation (`workspace`, `runner`, `artifacts`, `fixture`,
`oracle`), native spike verification, and the exact raw-count 100.00% coverage
gate.
