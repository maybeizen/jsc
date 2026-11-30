# ADR 0002: Strict-script scope, Node differential oracle, and Test262 conformance

- **Status:** Proposed
- **Date:** 2026-11-30
- **Owner:** maintainer (language scope and conformance contract per GOAL.md §14)

## Context

`GOAL.md` §7 requires `njc` to use a pinned published ECMAScript specification as
the normative reference, start with strict-mode scripts (rejecting sloppy-mode
source rather than silently imposing strict semantics), defer ES modules, and
verify behavior against a pinned Node.js differential oracle (`GOAL.md` §11) and
a pinned Test262 revision with honest status reporting (`GOAL.md` §11, §21.2).

Week 1 research in
[`docs/research/week-01/strict-scope-and-test262.md`](../research/week-01/strict-scope-and-test262.md)
verified three load-bearing facts on the pinned toolchain (`ADR 0001`):

1. In Oxc `0.160.0`, `SourceType::cjs()` enables top-level `return` and
   top-level `new.target` (`oxc_parser-0.160.0/src/lib.rs:931-936`), whereas
   `SourceType::script()` enforces the standard ECMAScript `Script` goal.
2. Oxc `0.160.0` implements ECMA-262 §11.2.1 directive prologues and exposes
   `Program::has_use_strict_directive()`, which rejects escaped/parenthesized
   forms (`"\u0075se strict"`, `("use strict")`), but `oxc_parser` does **not**
   enforce all strict-mode early errors (e.g., `with` statements).
3. Local Node.js `v26.13.1` (V8 `14.6.202.34-node.40`) wraps `.js` files in a
   CommonJS function by default and formats `-0` via `console.log` as `-0`
   (unlike `String(-0)` -> `"0"`), requiring explicit `Script`-goal execution
   and normalization rules for differential testing.

## Alternatives

### Normative specification edition
1. **ECMA-262 2026 (17th Edition, June 2026) (proposed).** Current published
   edition; aligns with pinned Node.js `v26.13.1` and Oxc `0.160.0`.
2. **ECMA-262 2025 (16th Edition, June 2025) or 2024 (15th Edition, June 2024).**
   Identical semantics for `njc`'s v0.1 subset, but older section numbering and
   slight drift from the 2026 oracle/parser toolchain.
3. **Unpinned living draft (`tc39.es/ecma262`).** Violates `GOAL.md` §7.

### Entry-point strictness policy
1. **Parse with `SourceType::script()` and require top-level `"use strict";`
   directive prologue (proposed).** Rejects sloppy-mode scripts with an
   actionable diagnostic; guarantees valid `njc` inputs have identical strict
   semantics in any standard JS engine.
2. **Implicitly force strict mode on all scripts without `"use strict";`.**
   Rejected: violates `GOAL.md` §7 ("reject unsupported sloppy-mode behavior
   rather than silently imposing strict semantics on arbitrary source").
3. **Parse with `SourceType::cjs()`.** Rejected: silently accepts non-standard
   top-level `return` and `new.target`.

### Node.js differential oracle execution
1. **Pinned `node v26.13.1` via `.nvmrc` + `vm.runInNewContext` `Script` runner
   (proposed).** Enforces true ECMAScript `Script` goal without CommonJS
   wrapper or Node globals (`module`, `require`, `process`).
2. **Direct `node <file.js>` invocation.** Rejected: runs in CommonJS wrapper
   mode (`this !== globalThis`, top-level `return` accepted).

## Decision

1. **Normative reference:** Pin **ECMA-262 2026 (17th Edition, June 2026)** as
   the normative specification for `njc` v0.1.
2. **Strict-mode script entry point:**
   - `crates/frontend` parses all input files with `oxc_span::SourceType::script()`.
   - A script is accepted only if `program.has_use_strict_directive()` is `true`.
   - Scripts lacking a valid `"use strict"` directive prologue are rejected at
     compile time with an actionable diagnostic explaining how to add a
     top-level `"use strict";` directive (and diagnosing malformed directives
     such as escaped or parenthesized strings).
   - `crates/frontend` and `crates/semantics` explicitly enforce strict-mode
     early errors not caught by `oxc_parser` and reject unsupported AST nodes
     even in unreachable code (`GOAL.md` §6).
   - ES modules (`import`/`export`, `import.meta`, dynamic `import()`) remain
     deferred in v0.1 and receive explicit unsupported-feature diagnostics.
3. **Node.js differential oracle:**
   - Pin Node.js **`v26.13.1`** in `.nvmrc` and CI (`actions/setup-node`).
   - `crates/test-harness` verifies the Node version before running differential
     tests and executes fixtures under true `Script` semantics using a minimal
     `vm.runInNewContext` runner with `NO_COLOR=1` and a deterministic primitive
     `console.log`.
   - Differential comparison matches normalized `stdout` (`\r\n` -> `\n`),
     exit-status class (`0` vs nonzero), and uncaught ECMAScript error
     constructor name (`Error`, `TypeError`, `ReferenceError`, `RangeError`,
     `SyntaxError`). Host-specific object formatting, stack traces, engine
     error message wording, and `console.log(-0)` formatting are excluded from
     equivalence criteria.
4. **Test262 conformance harness:**
   - Pin an exact 40-character `tc39/test262` commit SHA in
     `tests/conformance/test262.pin` when the harness is scaffolded.
   - Parse `/*--- ... ---*/` YAML frontmatter (`onlyStrict`, `noStrict`,
     `module`, `raw`, `async`, `negative`, `features`, `includes`) per
     `INTERPRETING.md`:
     - Run `onlyStrict` and default scripts in strict mode only (recording that
       non-strict variants are not run).
     - Classify `noStrict`, `module`, and unsupported-`features` tests as
       `unsupported`.
     - Run `raw` tests unmodified (never silently prepending `"use strict";`).
     - Support `async` via `$DONE` / `doneprintHandle.js` once Promise/async
       milestones land.
     - Require `negative.phase: parse` tests to fail with a syntax/early-error
       diagnostic (never counting an "unsupported feature" error as a pass) and
       `negative.phase: runtime` tests to fail with the matching error type.
   - Track every test in exactly one of five buckets — `passed`, `failed`,
     `skipped`, `unsupported`, `harness-error` — in a versioned manifest. Never
     report `skipped` or `unsupported` as `passed`, and never report a
     whole-suite percentage from a filtered subset.

## Consequences

- **Positive:** Every accepted `njc` program is valid standard strict-mode
  ECMAScript with identical observable semantics under both `njc` and a
  spec-compliant `Script` oracle. Conformance reporting cannot overstate
  coverage or mask regressions.
- **Negative:** Scripts without `"use strict";` (including the illustrative
  snippet in `GOAL.md` §3 unless `"use strict";` is prepended) are rejected by
  default. Upstream Test262 harness files (`sta.js`, `assert.js`) will require a
  subset compatibility audit before Week 15.
- **Open maintainer questions:** Final confirmation of ECMA-262 2026 vs 2025,
  whether to keep `"use strict";` strictly required with no opt-in CLI flag, and
  the exact Test262 commit SHA when `tests/conformance/` is created.

## Migration

- Update `crates/frontend/tests/toolchain_compat.rs` from `SourceType::cjs()` to
  `SourceType::script()` once this ADR is accepted.
- Add `.nvmrc` containing `v26.13.1` and update `docs/compatibility.md` and
  `docs/testing.md` with the accepted edition and Node pin.
- Reversing or widening scope (e.g., adding ES modules or sloppy mode) requires
  a superseding ADR and corresponding Test262 manifest updates.

## Tests

- `crates/frontend` unit tests: valid `"use strict";` prologue accepted;
  missing, escaped, parenthesized, or post-statement directives rejected with
  stable error code; top-level `return`, `new.target`, `await`, `import`/`export`
  rejected; strict-mode early errors (`with`, duplicate params) rejected.
- `crates/test-harness` unit tests: Node version pin enforcement, `Script`-goal
  isolation (`this === globalThis`, no `module`/`require`), output/error
  normalization, Test262 frontmatter parsing, negative-phase honesty check, and
  five-bucket manifest reporting.
