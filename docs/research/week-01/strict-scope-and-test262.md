# Week 1 research: strict-script scope, Node oracle, and Test262 conformance

Recorded 2026-11-30 on the development host. This note supports
[`ADR 0002`](../../adr/0002-strict-script-scope-and-conformance.md) and fulfills
`GOAL.md` §7, §11, §17, and §19.2.

---

> Day 6 accepted ECMA-262 2026 and the explicit strict-script directive in [ADR 0002](../../adr/0002-strict-script-scope-and-conformance.md). The Test262 revision and harness remain provisional.

## 1. Verified local facts

All values below were obtained directly from commands and pinned crate sources on
this host (no fabricated or assumed outputs).

### 1.1 Host Node.js environment

| Command | Observed output |
|---|---|
| `node --version` | `v26.13.1` |
| `node -p "process.versions.v8"` | `14.6.202.34-node.40` |
| `node -e '"use strict"; console.log(typeof globalThis, this === globalThis, typeof module);'` | `object true object` |
| `printf '"use strict"; console.log(this === globalThis, String(-0));\n' \| node` | `true 0` |
| `node -e '"use strict"; return 1;'` | `SyntaxError: Illegal return statement` (exit `1`) |
| `node -e 'console.log(-0, NaN, Infinity, undefined, null, true, "hi")'` | `-0 NaN Infinity undefined null true hi` |
| `node -e '"use strict"; throw new TypeError("boom");'` | `TypeError: boom` + stack trace + `Node.js v26.13.1` (exit `1`) |
| `node -e '"use strict"; Promise.reject(new Error("unhandled"));'` | `Error: unhandled` + stack trace + `Node.js v26.13.1` (exit `1`) |

Key behavioral observations from Node `v26.13.1`:
- `node -e` and `node` reading stdin evaluate under `node:internal/vm` (ECMAScript
  `Script` goal: `this === globalThis` is `true`, top-level `return` is a
  `SyntaxError`), **but** `typeof module` is still `"object"` in the default REPL/eval
  context, and running `node <file.js>` wraps `.js` files in a CommonJS function
  wrapper (allowing top-level `return` and binding `this` to `exports`).
- `console.log(-0)` prints `-0` (via Node's `util.inspect`), whereas `String(-0)`
  produces `"0"` per ECMA-262 `Number::toString`.
- Both uncaught exceptions and unhandled promise rejections exit with code `1`
  and print host-specific source snippets, stack frames, and a `Node.js v26.13.1`
  footer to `stderr`.
- Neither `.nvmrc` nor `.node-version` exists in the repository yet.

### 1.2 Pinned Oxc 0.160.0 source inspection

Inspected directly in the local Cargo registry cache (`oxc_span-0.160.0`,
`oxc_ast-0.160.0`, `oxc_parser-0.160.0`):

1. **`SourceType::script()` vs `SourceType::cjs()`**
   - `oxc_span-0.160.0/src/source_type.rs:278-285`: `SourceType::script()` sets
     `language: Language::JavaScript`, `module_kind: ModuleKind::Script`,
     `variant: LanguageVariant::Standard`.
   - `oxc_span-0.160.0/src/source_type.rs:239-246`: `SourceType::cjs()` sets
     `module_kind: ModuleKind::CommonJS`.
   - `oxc_parser-0.160.0/src/lib.rs:923-938`:
     - `source_type.is_module()` enables top-level `await` (`ctx.and_await(true)`).
     - `source_type.is_commonjs()` enables **top-level `return`**
       (`ctx.and_return(true)`) and **top-level `new.target`**
       (`ctx.and_new_target(true)`), because CommonJS files are wrapped in a
       function.
     - `SourceType::script()` disables top-level `await`, top-level `return`, and
       top-level `new.target`.
   - `oxc_parser-0.160.0/src/js/module.rs:457-458`: both `is_script()` and
     `is_commonjs()` reject top-level `import` and `export` declarations with
     `diagnostics::module_code(...)`.
   - `oxc_span-0.160.0/src/source_type.rs:449-451`: `SourceType::is_strict()`
     returns `self.is_module()` only (i.e., `false` for `SourceType::script()`).
   - **Implication for existing spike:** `crates/frontend/tests/toolchain_compat.rs`
     currently calls `SourceType::cjs()`. Production frontend code in `crates/frontend`
     **must** use `SourceType::script()`, not `SourceType::cjs()`, so top-level
     `return` and `new.target` are rejected per ECMA-262 `Script` grammar.

2. **Directive prologue & `"use strict"` detection**
   - `oxc_parser-0.160.0/src/js/statement.rs:71-94`: `parse_directives_and_statements`
     implements ECMA-262 §11.2.1 Directive Prologues:
     - Recognizes leading bare string-literal `ExpressionStatement`s before any
       non-directive statement.
     - Excludes parenthesized strings (`("use strict")`) because the leading token
       is not `Kind::Str`, and excludes compound expressions (`"use strict" + ""`)
       because the parsed expression is not `Expression::StringLiteral`.
     - Stores the raw unquoted source slice
       `&source_text[string.span.start + 1 .. string.span.end - 1]` in
       `Directive::directive`. Consequently, escape sequences
       (`"\u0075se strict"`) and line continuations (`"use \\\nstrict"`) do **not**
       equal `"use strict"`, matching ECMA-262 §11.2.1.
   - `oxc_ast-0.160.0/src/ast_impl/js.rs:19-20` and `:1159-1166`:
     `Program::has_use_strict_directive(&self) -> bool` checks
     `self.directives.iter().any(Directive::is_use_strict)`, where
     `Directive::is_use_strict(&self)` checks `self.directive == "use strict"`.

3. **Strict-mode early errors are NOT all enforced by `oxc_parser`**
   - `oxc_parser-0.160.0/src/js/statement.rs:744-750` parses `with (...)` without
     emitting a diagnostic.
   - Strict-mode early errors (e.g., `with` statement, duplicate formal parameter
     names, legacy octal numeric/escape literals, `delete` of an unqualified
     identifier, binding/assigning `eval` or `arguments`, strict-mode reserved
     words such as `implements`, `interface`, `package`, `private`, `protected`,
     `public`, `static`, `yield`, `let` as identifiers) are not fully rejected by
     `oxc_parser` alone.
   - Therefore, `njc`'s `frontend` and `semantics` crates **must** enforce all
     strict-mode early errors (and reject unsupported AST nodes, including inside
     unreachable code per `GOAL.md` §6) rather than assuming `oxc_parser` catches
     them.

---

## 2. Proposed decisions

### 2.1 Normative ECMAScript specification edition

- **Proposed pin:** **ECMA-262 2026 (17th Edition, approved June 30, 2026)** as
  the normative reference.
- **Rationale:**
  - It is the current published edition as of November 2026 and aligns with our
    2026 toolchain: pinned Node.js `v26.13.1` (V8 `14.6.202.34-node.40`) and
    pinned Oxc `0.160.0` (2026-11-23).
  - For `njc`'s v0.1 subset (`GOAL.md` §7: primitives, bindings/TDZ, control flow,
    functions/closures, UTF-16 strings, arrays, plain objects, core errors,
    `Promise`, `async`/`await`), core algorithms are identical across ES2024
    (15th), ES2025 (16th), and ES2026 (17th), so pinning the latest published
    edition avoids spec-vs-oracle drift without adding v0.1 scope.
- **Alternatives considered:**
  - ECMA-262 2025 (16th Edition, June 2025) or ECMA-262 2024 (15th Edition,
    June 2024): slightly older section numbers; no semantic benefit for v0.1,
    though either is viable if the maintainer prefers an older stable snapshot.
  - Living draft (`tc39.es/ecma262` unpinned): rejected per `GOAL.md` §7 ("pinned
    published ECMAScript specification").

### 2.2 Strict-mode script entry-point contract

- **Parse goal:** Every input `.js` file is parsed with `SourceType::script()`
  (standard ECMAScript `Script` goal, never `SourceType::cjs()`, `mjs()`, or
  `unambiguous()`).
- **Mandatory `"use strict"` directive prologue:**
  - After parsing succeeds without syntax diagnostics, `crates/frontend` checks
    `program.has_use_strict_directive()`.
  - If `false`, compilation **fails** with a dedicated, actionable diagnostic
    (e.g., `E0101`: sloppy-mode scripts are not supported; add a top-level
    `"use strict";` directive prologue).
  - If the script contains a malformed or misplaced strict directive (e.g.
    `"\u0075se strict"`, `("use strict")`, or `"use strict"` after a statement),
    the diagnostic should explain why it did not activate strict mode per
    ECMA-262 §11.2.1.
  - `njc` **never** silently executes a sloppy-mode script under strict semantics
    (`GOAL.md` §7).
- **Strict-mode early errors & unsupported syntax:**
  - `crates/frontend` / `crates/semantics` validate the full AST (including
    unreachable blocks per `GOAL.md` §6) and enforce strict-mode early errors
    that `oxc_parser` permits.
  - `import`/`export` declarations, `import.meta`, and dynamic `import(...)` are
    explicitly rejected with diagnostics noting that ES modules are deferred in
    v0.1.

### 2.3 Node.js differential oracle pinning and normalization

- **Version pin:** Pin exact Node.js `v26.13.1` in `.nvmrc` (matching the
  development host) and configure CI (`actions/setup-node`) to read `.nvmrc`.
  The differential harness (`crates/test-harness`) checks `node --version` at
  startup and fails on mismatch.
- **Oracle execution mode (avoiding CommonJS wrapper leakage):**
  - Do **not** run `node <fixture.js>` directly, because Node wraps `.js` files
    in a CommonJS module function (`this !== globalThis`, top-level `return`
    allowed, `module`/`exports`/`require` in scope).
  - Execute fixtures via a small checked-in Node runner script using
    `vm.runInNewContext(source, sandbox, { filename })` where `sandbox` exposes
    only a deterministic `console.log` helper (and no `module`, `require`,
    `process`, or `Buffer`), ensuring true ECMAScript `Script` evaluation.
    *(Alternative: `node` reading stdin, which uses `Script` goal but still
    exposes Node globals like `module` and `process`.)*
- **Normalization rules (what is compared vs excluded):**
  - **Compared:**
    1. Normalized `stdout` (`\r\n` -> `\n`), using `NO_COLOR=1` and non-TTY stdio.
    2. Exit-status class: `0` for normal completion; nonzero (`1`) for uncaught
       runtime exceptions or unhandled promise rejections.
    3. For uncaught exceptions: the ECMAScript error constructor name
       (`Error`, `TypeError`, `ReferenceError`, `RangeError`, `SyntaxError`),
       and for explicitly user-thrown `new Error("msg")`, optionally the exact
       message string when asserted by the fixture.
  - **Excluded (never used as equivalence criteria):**
    1. Host-specific `util.inspect` formatting of objects, arrays, or functions.
    2. Stack traces, file paths, line/column carets, source snippets, and
       `Node.js v26.13.1` footers.
    3. Engine-specific wording of runtime error messages (e.g., V8's
       `Cannot read properties of undefined` vs `njc`'s wording).
    4. `console.log(-0)` formatting: differential fixtures must test signed zero
       via `Object.is(x, -0)` or `1 / x === -Infinity` rather than relying on
       `console.log(-0)` output (`-0` in Node vs `"0"` from `String(-0)`).

### 2.4 Test262 integration design

- **Revision pinning:**
  - Pin an exact 40-character commit SHA of `tc39/test262` in a versioned file
    (e.g., `tests/conformance/test262.pin`) when the conformance harness is
    scaffolded (Week 15 or earlier). Never track floating `main`.
- **Frontmatter parsing (`/*--- ... ---*/`):**
  - Parse YAML frontmatter per Test262 `INTERPRETING.md`:
    - `flags`:
      - `onlyStrict`: prepend `"use strict";\n` and run once.
      - `noStrict`: classify as `unsupported` (sloppy mode is out of scope).
      - Default (neither `onlyStrict` nor `noStrict`, and not `raw`/`module`):
        run **strict-mode variant only** (prepend `"use strict";\n`) and
        explicitly record that the non-strict variant is not executed.
      - `module`: classify as `unsupported` (ES modules deferred).
      - `raw`: run unmodified with **no** harness and **no** `"use strict";`
        prepended. If a `raw` test lacks `"use strict"`, classify as
        `unsupported` (unless it is specifically testing directive-prologue
        rejection) — never silently prepend `"use strict";`.
      - `async`: inject `$DONE` / `doneprintHandle.js`; require
        `Test262:AsyncTestComplete` on stdout and exit code `0`. Fail if
        `$DONE(err)` is called or `$DONE()` is never called before process exit.
      - `CanBlockIsFalse` / `CanBlockIsTrue` / `non-deterministic`: classify
        unsupported concurrency/Atomics tests as `unsupported`.
    - `negative`: `{ phase, type }`:
      - `phase: parse`: must fail during `njc` parse/early-error validation with
        a syntax/early-error diagnostic. **Crucial rule:** an `njc`
        "unsupported feature" diagnostic must **not** count as passing a
        `negative.phase: parse` test (classify as `unsupported` or `failed`).
      - `phase: resolution`: classify as `unsupported` while modules are deferred.
      - `phase: runtime`: must compile cleanly and exit nonzero at runtime with
        an uncaught error matching `negative.type`.
    - `features`: match against `njc`'s explicit supported-feature allowlist;
      tests requiring any deferred/unsupported feature (`BigInt`, `Symbol`,
      `Proxy`, `RegExp`, `class`, `generators`, `Intl`, `TypedArray`,
      `SharedArrayBuffer`, `top-level-await`, etc.) are classified `unsupported`.
    - `includes`: prepend requested files from `harness/` in order after
      `sta.js` and `assert.js` (skipped for `raw`).
- **Harness helpers (`sta.js`, `assert.js`, `doneprintHandle.js`):**
  - Standard Test262 tests require `harness/sta.js`, `harness/assert.js`, and
    (for `async` tests) `harness/doneprintHandle.js` plus a host `print()`
    binding.
  - **Audit requirement:** Upstream `sta.js` and `assert.js` use constructs that
    are deferred in early `njc` milestones (e.g., `new Test262Error(...)`,
    `Object.defineProperty`, `Function.prototype.toString`, `typeof` / `Symbol`
    checks). Before Week 15, audit upstream harness files against `njc`'s
    supported subset; if a subset-compatible harness shim is temporarily needed,
    document every difference and verify it never weakens assertions.
- **Honest manifest tracking (`GOAL.md` §11 & §21.2):**
  - Classify every test in the pinned corpus/manifest into exactly one of five
    mutually exclusive buckets:
    `passed`, `failed`, `skipped`, `unsupported`, `harness-error`.
  - Never count `skipped` or `unsupported` as `passed`.
  - Never report a whole-suite compliance percentage derived from a filtered
    subset; always report exact counts per bucket and the selected manifest
    denominator.
  - Maintain a versioned expected-results manifest so any regression on a
    previously passing test fails CI immediately.

---

## 3. Test plan (falsification criteria)

1. **Frontend strict-script unit tests (`crates/frontend`):**
   - Accepts `"use strict";` (double or single quotes, leading comments/whitespace,
     multiple directives before `"use strict";`).
   - Rejects sloppy-mode scripts (empty script, script with no directive,
     `"\u0075se strict"`, `("use strict")`, `"use strict"` after a statement)
     with stable error code and span.
   - Rejects top-level `return`, top-level `new.target`, top-level `await`, and
     `import`/`export` statements under `SourceType::script()`.
   - Rejects strict-mode early errors (`with`, duplicate params, etc.) even
     inside unreachable branches.
2. **Differential harness self-tests (`crates/test-harness`):**
   - Verifies Node version check fails on mismatch.
   - Verifies `Script` goal execution (`this === globalThis`, top-level `return`
     rejected, no `module`/`require` leakage).
   - Verifies stdout/exit-status/error-type normalization ignores stack traces
     and host footers.
3. **Test262 harness unit tests (`crates/test-harness`):**
   - Parses `onlyStrict`, `noStrict`, `module`, `raw`, `async`, `negative`,
     `features`, and `includes` frontmatter accurately.
   - Verifies an "unsupported feature" compile error does **not** pass a
     `negative.phase: parse` test.
   - Verifies `skipped` and `unsupported` counts are never folded into `passed`.

---

## 4. Unresolved maintainer choices

1. **ECMA-262 edition pin:** Confirm **ECMA-262 2026 (17th Edition)** vs
   **ECMA-262 2025 (16th Edition)** as the normative reference in ADR 0002.
2. **`GOAL.md` §3 illustrative acceptance program:** The example in `GOAL.md` §3
   does not include `"use strict";` at line 1. Confirm whether:
   - *(Recommended)* All accepted `njc` scripts must include an explicit
     `"use strict";` directive prologue (and the acceptance test fixture adds
     `"use strict";` at line 1), **or**
   - `njc` also supports an explicit opt-in CLI flag (e.g., `--strict`) for
     scripts without a directive prologue (risking divergence from standard
     `Script` semantics if misused).
3. **Differential oracle Node runner:** Confirm `vm.runInNewContext` sandbox
   runner (cleanest `Script` isolation, zero Node globals) vs raw `node` stdin.
4. **Test262 commit SHA:** Exact SHA to be pinned when `tests/conformance/` is
   populated (and whether to vendor only the selected subset or fetch the full
   pinned tarball in CI).
