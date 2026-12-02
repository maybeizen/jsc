# Week 2 Day 9 Research: Frontend Architecture & Pinned Oxc `0.160.0` API

Recorded 2026-12-01. Supports `GOAL.md` §§ 6, 7, 10, 14, 19.2 and [`ADR 0002`](../../adr/0002-strict-script-scope-and-conformance.md).

All symbol names, file paths, and line numbers below were verified directly against the pinned `0.160.0` crate sources in the local Cargo registry (`oxc_allocator-0.160.0`, `oxc_ast-0.160.0`, `oxc_diagnostics-0.160.0`, `oxc_parser-0.160.0`, `oxc_span-0.160.0`).

---

## 1. Oxc `0.160.0` Parser, Allocator & Diagnostic API

### 1.1 `Allocator`, `Parser`, and `ParserReturn<'a>`

- **`Allocator`** (`oxc_allocator-0.160.0/src/allocator.rs:11-53`): Bump-allocated memory arena. `Allocator::new()` / `Allocator::default()` creates an arena lazily; `Allocator::reset()` rewinds the largest chunk for reuse.
- **`Parser<'a, C>`** (`oxc_parser-0.160.0/src/lib.rs:312-386`):
  - `Parser::new(allocator: &'a Allocator, source_text: &'a str, source_type: SourceType) -> Self` (`lib.rs:327-330`)
  - `Parser::with_options(self, options: ParseOptions) -> Self` (`lib.rs:336-339`)
  - `ParseOptions` (`lib.rs:246-307`) defaults: `allow_return_outside_function: false`, `preserve_parens: true`, `allow_v8_intrinsics: false`, `enable_ident_hashes: true` (and `parse_regular_expression: false` when feature `regular_expression` is enabled).
  - `Parser::parse(self) -> ParserReturn<'a>` (`lib.rs:385-434`).
  - Source length limit (`lib.rs:133-145`): `u32::MAX - 256` bytes on 64-bit targets (`Span` uses `u32` byte offsets).
- **`ParserReturn<'a>`** (`oxc_parser-0.160.0/src/lib.rs:173-224`):
  - **Note on `0.160.0` naming:** `ParserReturn<'a>` uses **`diagnostics: Diagnostics`** and **`fatal_error: bool`** (not `errors` or `panicked` from older Oxc releases).
  - Fields:
    - `pub program: Program<'a>` (`lib.rs:189`)
    - `pub module_record: ModuleRecord<'a>` (`lib.rs:192`)
    - `pub diagnostics: Diagnostics` (`lib.rs:199`)
    - `pub irregular_whitespaces: Box<[Span]>` (`lib.rs:202`)
    - `pub tokens: ArenaVec<'a, Token>` (`lib.rs:207`)
    - `pub fatal_error: bool` (`lib.rs:220`)
    - `pub is_flow_language: bool` (`lib.rs:223`)

### 1.2 `SourceType::script()` Configuration

Verified in `oxc_span-0.160.0/src/source_type.rs:278-285, 391-451`:
- `SourceType::script()` sets `language: Language::JavaScript`, `module_kind: ModuleKind::Script`, `variant: LanguageVariant::Standard`.
- Predicate values for `SourceType::script()`:
  - `is_script()` -> `true` (`source_type.rs:391-393`)
  - `is_javascript()` -> `true` (`source_type.rs:423-425`)
  - `is_module()` -> `false` (`source_type.rs:398-400`)
  - `is_commonjs()` -> `false` (`source_type.rs:412-414`)
  - `is_typescript()` -> `false` (`source_type.rs:430-432`)
  - `is_jsx()` -> `false` (`source_type.rs:442-444`)
  - `is_strict()` -> `false` (`source_type.rs:449-451`, returns `self.is_module()` only; ignores `"use strict";` directives).
- In `ParserImpl::default_context` (`oxc_parser-0.160.0/src/lib.rs:923-938`), `SourceType::script()` leaves `Context::Await`, `Context::Return`, and `Context::NewTarget` all `false`.

### 1.3 `Diagnostics` and `OxcDiagnostic`

Verified in `oxc_diagnostics-0.160.0/src/lib.rs:91-249`, `protocol.rs:59-68`, `oxc_span-0.160.0/src/span.rs:90-101`, `labeled_span.rs:5-100`:
- `Diagnostics(Vec<OxcDiagnostic>)` (`lib.rs:91`) implements `Deref<Target = Vec<OxcDiagnostic>>`, `has_errors()`, `has_warnings()`, `errors()`, `warnings()`.
- `OxcDiagnostic` (`lib.rs:192-208`) derefs to `OxcDiagnosticInner` (`lib.rs:235-243`) with fields:
  - `pub message: Cow<'static, str>`
  - `pub labels: Labels` (`smallvec::SmallVec<[LabeledSpan; 2]>`, `lib.rs:84`)
  - `pub help: Option<Cow<'static, str>>`
  - `pub note: Option<Cow<'static, str>>`
  - `pub severity: Severity` (`Advice | Warning | Error`, `protocol.rs:60-68`)
  - `pub code: OxcCode` (`scope: Option<Cow<'static, str>>`, `number: Option<Cow<'static, str>>`, `lib.rs:211-214`)
  - `pub url: Option<Cow<'static, str>>`
- Each `LabeledSpan` (`labeled_span.rs:5-88`) wraps `span: Span`, `label: Option<String>`, `primary: bool`.
- `Span` (`span.rs:90-101`) stores 0-based UTF-8 byte offsets `pub start: u32` and `pub end: u32`.

### 1.4 Error Recovery & Mandatory Rejection Gate

Per `oxc_parser-0.160.0/src/lib.rs:151-167, 209-220`:
- Recoverable syntax error: `ret.diagnostics` is non-empty, `ret.fatal_error` is `false`, and `ret.program` contains a partially recovered AST that may be semantically invalid.
- Unrecoverable syntax error: `ret.fatal_error` is `true`, `ret.program` is empty, and `ret.diagnostics` contains at least one diagnostic.
- **`njc` frontend contract:** Reject any parse where `ret.fatal_error || !ret.diagnostics.is_empty()`. Never lower or validate a partially recovered AST.

### 1.5 `Program<'a>` Fields & Helpers

Verified in `oxc_ast-0.160.0/src/ast/js.rs:55-71` and `oxc_ast-0.160.0/src/ast_impl/js.rs:12-22, 1159-1166`:
- `Program<'a>` fields:
  - `pub node_id: Cell<NodeId>`
  - `pub span: Span`
  - `pub source_type: SourceType`
  - `pub source_text: &'a str`
  - `pub comments: Vec<'a, Comment>`
  - `pub hashbang: Option<Hashbang<'a>>`
  - `pub directives: Vec<'a, Directive<'a>>`
  - `pub body: Vec<'a, Statement<'a>>`
  - `pub scope_id: Cell<Option<ScopeId>>`
- `Program::has_use_strict_directive(&self) -> bool` checks `self.directives.iter().any(Directive::is_use_strict)`, where `Directive::is_use_strict` checks `self.directive == "use strict"`.

---

## 2. ECMAScript `Script` & Strict-Mode Early Errors

`oxc_semantic` is **not** in `Cargo.lock` / workspace dependencies. `oxc_parser` explicitly offloads strict-mode binding and semantic syntax checks (`oxc_parser-0.160.0/src/lib.rs:27-28`, `js/expression.rs:163`, `js/statement.rs:615`).

### 2.1 What `oxc_parser` 0.160.0 Catches vs Does NOT Catch in `SourceType::script()`

| Construct / Early Error | Caught by `oxc_parser`? | Evidence in `oxc_parser-0.160.0` | Required `njc` Action |
|---|---|---|---|
| Top-level `return` | **Yes** | `lib.rs:931-933`, `js/statement.rs:735-739` | Forward parser diagnostic |
| Top-level `new.target` | **Yes** | `lib.rs:934-936` | Forward parser diagnostic |
| Top-level `import` / `export` decls | **Yes** | `js/module.rs:457-458` | Forward parser diagnostic (or unsupported-ESM note) |
| `import.meta` | **Yes** | `js/module.rs` (module-only meta property) | Forward parser diagnostic |
| TypeScript / JSX syntax | **Yes** | `is_ts = false`, `is_jsx() = false` | Forward parser diagnostic |
| Invalid template escapes (`` `\01` ``, `` `\8` ``) | **Yes** | `lexer/unicode.rs:389-402` | Forward parser diagnostic |
| `with (obj) stmt` | **No** | `js/statement.rs:744-750` (no diagnostic) | Reject in `frontend`/`semantics` |
| Duplicate formal parameters (`function f(a, a) {}`) | **No** | Not checked in `js/function.rs` | Reject in `semantics` (and `frontend` when functions added) |
| `eval` / `arguments` as binding or assignment target | **No** | `js/expression.rs:162-169` | Reject in `frontend`/`semantics` |
| Legacy octal numeric literals (`010`) & non-octal decimals (`08`, `09`) | **No** | `lexer/numeric.rs:122-151` | Reject in `frontend` via `NumericLiteral::raw` |
| Legacy octal / non-octal string escapes (`"\01"`, `"\8"`, `"\9"`) | **No** | `lexer/unicode.rs:371-406` | Reject in `frontend` via `StringLiteral::raw` |
| `delete` on unqualified identifier (`delete x`) | **No** | `js/operator.rs:85` | Reject in `frontend`/`semantics` |
| Strict-mode reserved words (`implements`, `interface`, `let`, `package`, `private`, `protected`, `public`, `static`, `yield`) as identifiers | **No** | `lexer/kind.rs:244-273, 390-392` (`is_identifier()` allows them) | Reject in `frontend`/`semantics` |
| HTML close comment `-->` (`Annex B.1.1`) | **No** | `lexer/punctuation.rs:65` (`!self.source_type.is_strict()` is `true` for `script()`) | Document / reject if encountered |

### 2.2 Directive Prologue Rules (ECMA-262 §11.2.1)

Verified in `oxc_parser-0.160.0/src/js/statement.rs:71-95` and `crates/frontend/tests/toolchain_compat.rs:37-90`:
- **Leading comments / whitespace:** Skipped by lexer before `Directive`; `"use strict";` is recognized.
- **Multiple directives:** Loop continues while `expecting_directives && p.at(Kind::Str)`; `"other"; "use strict";` sets `has_use_strict_directive() == true`.
- **Single vs double quotes:** Both `'use strict';` and `"use strict";` slice `&source_text[start+1..end-1] == "use strict"` and return `true`.
- **ASI:** `p.asi()` runs after `parse_expr()`, so `"use strict"\nconsole.log(1)` is recognized.
- **Escaped `"use strict"` (`"\u0075se strict";`):** Raw slice is `\u0075se strict` != `"use strict"` -> `has_use_strict_directive() == false`.
- **Parenthesized `("use strict");`:** Token is `Kind::LParen`, not `Kind::Str` -> parsed into `body` as `ExpressionStatement`, `has_use_strict_directive() == false`.
- **Post-statement strings (`1; "use strict";`):** `expecting_directives` becomes `false` after first non-directive statement -> `has_use_strict_directive() == false`.
- **Nested function `"use strict";`:** A top-level sloppy script with `"use strict";` only inside a nested function has `program.has_use_strict_directive() == false` and is rejected per `ADR 0002`.

---

## 3. AST Ownership & Lifetime Strategy

`Program<'a>` borrows `'a` from both `&'a Allocator` (AST nodes) and `&'a str` (`Program::source_text` and unescaped/raw slices).

### 3.1 Recommended Pattern: Caller-Owned Arena / Scoped Session (No `ouroboros`, No `unsafe`)

1. **Direct two-step or scoped API in `crates/frontend`:**
   - Caller (e.g., `njc-cli` or `FrontendSession`) owns `SourceFile { path, text: String }` and `allocator: Allocator`.
   - `frontend::parse_and_validate<'a>(allocator: &'a Allocator, source: &'a SourceFile) -> Result<ValidatedProgram<'a>, Vec<Diagnostic>>` returns a lifetime-bound `ValidatedProgram<'a>` (wrapping `Program<'a>`).
   - `crates/lowering` consumes `ValidatedProgram<'a>` and produces owned, lifetime-free `njc-ir` (`GOAL.md` §4: Oxc AST types never cross past lowering).
   - Once lowering finishes, `Program<'a>` and `Allocator` are dropped (or `allocator.reset()` is called).
2. **Why not self-referential structs (`ouroboros`)?**
   - Adds an unnecessary proc-macro/unsafe-heavy dependency when the AST only needs to live across `frontend -> semantics -> lowering` within a single compilation unit.
   - Keeping `'a` explicit in `frontend`/`semantics`/`lowering` is zero-cost, 100% safe Rust (`#[deny(unsafe_op_in_unsafe_fn)]`), and trivial to unit-test.

---

## 4. Initial Week 2 Syntax Acceptance Matrix

Target smoke program: `"use strict"; console.log(20 + 22);`

| Category | Definition | Week 2 Examples / Oxc AST Nodes | Expected `njc` Behavior |
|---|---|---|---|
| **1. Valid ECMAScript within current subset** | Accepted `Script` with `"use strict";` and supported Week 2 AST nodes | `Program` (`has_use_strict_directive() == true`), `Directive`, `ExpressionStatement`, `NumericLiteral` (decimal/hex/binary/0o-octal), `BinaryExpression` (`+`, `-`, `*`, `/`, `%`, `**`), `ParenthesizedExpression`, `IdentifierReference` (`console`), `StaticMemberExpression` (`console.log`), `ComputedMemberExpression`, `CallExpression` | Parse, validate, lower to IR, emit native ELF, execute |
| **2. Valid ECMAScript outside current subset** | Valid strict-mode `Script` syntax not yet implemented in Week 2 | `let`, `const`, `var`, `function`, `=>`, `if`, `while`, `for`, `try`, `class`, `async`/`await`, `StringLiteral`, `BooleanLiteral`, `NullLiteral`, `ArrayExpression`, `ObjectExpression`, `ImportExpression` (`import(...)`), unsupported operators (`&&`, `==`, `>>>`, etc.) | Reject with explicit **Unsupported Feature** diagnostic + span (even inside unreachable code per `GOAL.md` §6) |
| **3. Valid ECMAScript rejected by NativeJS source policy** | Valid JS `Script` that violates `ADR 0002` strict-script policy | Empty file, missing `"use strict";`, escaped `"\u0075se strict";`, parenthesized `("use strict");`, post-statement `"use strict";`, `"use strict";` only inside nested function | Reject with dedicated **Strict-Script Policy** diagnostic + actionable help |
| **4. Invalid ECMAScript syntax or early-error violations** | Syntax errors or ECMA-262 strict-mode early errors | Malformed tokens (`let = ;`), `import`/`export` decls, top-level `return`, top-level `new.target`, `import.meta`, TS/JSX syntax, strict-mode early errors (`with`, `010`/`08`, `"\01"`/`"\8"`, `delete x`, `eval`/`arguments` binding/assign, duplicate params, strict reserved words) | Reject with **Syntax / Early-Error** diagnostic + span (never classify as "unsupported feature") |
| **5. Internal compiler failures** | Unreachable invariants or unexpected compiler state | Bug in validator/lowering/IR/codegen | Distinct **ICE** diagnostic / nonzero exit; never produce a binary |
