# Week 2 Day 10 Research: ECMAScript 2026 Semantics & Minimal NativeJS IR (`njc-ir`)

Recorded 2026-12-01. Supports `GOAL.md` §§ 4, 6, 7.1, 7.7, 8.1, 8.3, 9, 19.2, [`ADR 0002`](../../adr/0002-strict-script-scope-and-conformance.md), [`ADR 0004`](../../adr/0004-value-representation-and-abi.md), [`ADR 0005`](../../adr/0005-explicit-completion-propagation.md), and [`day9-frontend-and-oxc.md`](./day9-frontend-and-oxc.md).

Normative language reference: **ECMA-262, 17th Edition (ECMAScript 2026)** (`ADR 0002`).

---

## 1. ECMAScript 2026 Expression Semantics (Week 2 Subset)

Target Week 2 smoke program:

```js
"use strict";
console.log(20 + 22);
```

### 1.1 `NumericLiteral` Evaluation (ECMA-262 §6.1.6.1, §12.9.3)

- `NumericLiteral` runtime semantics (`§12.9.3`) return `𝔽(MV of NumericLiteral)`, converting the mathematical value to an ECMAScript `Number` (IEEE-754 binary64, `§6.1.6.1`) using round-to-nearest, ties-to-even.
- Overflow (`≥ 2^1024 - 2^971`, e.g., `1e309`) rounds to `+Infinity`; underflow (`< 2^-1075`, e.g., `1e-324`) rounds to `+0`.
- `TAG_NUMBER` stores `f64::to_bits(n)` directly (`ADR 0004`). LLVM codegen must **never** emit fast-math flags on `Number` operations.

### 1.2 `ParenthesizedExpression` Evaluation (ECMA-262 §13.2.10)

- Grouping is semantically transparent: it overrides operator precedence in the AST and preserves exact left-to-right evaluation order.

### 1.3 `BinaryExpression` (`+`, `-`, `*`, `/`, `%`, `**`) Evaluation (ECMA-262 §13.6–§13.8, §13.15.3–§13.15.4)

- **Left-to-right operand evaluation (`§13.15.4`):** `lhs` is completely evaluated (and `GetValue`d) **before** `rhs` is evaluated.
- **Operator subtleties (`§6.1.6.1`):**
  - `+`, `-`, `*`, `/`: Standard IEEE-754 binary64 arithmetic.
  - `%` (`Number::remainder`, `§6.1.6.1.15`): Truncating remainder (same sign as dividend).
  - `**` (`Number::exponentiate`, `§6.1.6.1.3`): Differs from naive `libm::pow` / `llvm.pow.f64` (`NaN ** 0 === 1`, `1 ** Infinity === NaN`, `(-1) ** Infinity === NaN`), so future lowering must use a spec-compliant helper.
- **Week 2 operand restriction:** Week 2 does not yet implement `String`, `ToPrimitive`, or `ToNumeric`. Binary arithmetic operands must be `Number`-producing expressions; non-`Number` operands (e.g., `console.log(1) + 2`) are rejected at compile time with `UnsupportedSyntax` (`NJC-0300`).

### 1.4 `console.log` Host Binding (`GOAL.md` §8.3) & Unresolvable Identifiers

- `console` is a **host-provided global binding**, not an ECMAScript intrinsic.
- Resolving `console.log(...)` directly to `HostOp::ConsoleLog` is sound in Week 2 because:
  1. No user declarations (`let`, `const`, `var`, `function`, `class`) are allowed (no shadowing).
  2. No mutation (`=`, `++`, `--`, `delete`) is allowed.
  3. No `with` statement is allowed (strict-mode early error).
  4. No `eval` is allowed (`GOAL.md` §15).
  5. `console.log` is only accepted as a direct `CallExpression` callee (never escaping as a first-class value).
- Any other identifier or member expression (`foo`, `foo.bar`, `console.warn(1)`, `console.log` as a value, `Infinity`, `NaN`) is valid ECMAScript outside the Week 2 subset and must be rejected with `CODE_UNSUPPORTED_SYNTAX` (`NJC-0300`, `DiagnosticCategory::UnsupportedSyntax`), **never** `SyntaxError`.

---

## 2. Minimal NativeJS IR Design (`njc-ir`)

- **Independence:** `crates/ir` (`njc-ir`) depends only on `njc-diagnostics` (for `Span` and `SourceId`), with zero `oxc_*` or `inkwell`/LLVM dependencies.
- **Core types:** `ValueId(u32)` (`%0`), `BlockId(u32)` (`bb0`), `ValueCategory::{Number, Dynamic}`, `BinaryArithOp::{Add, Sub, Mul, Div, Rem, Exp}`, `HostOp::ConsoleLog`, `Instruction::{NumberConst, NumberBinary, HostCall}`, `Terminator::ReturnNormal`, `BasicBlock`, `IrFunction`, `IrProgram`.
- **Effect contract:** `HostCall` has observable side effects and must never be deleted, duplicated, or reordered by optimization passes.
- **Verifier (`verify_program`):** Enforces `MissingEntryBlock`, `BlockIdMismatch`, `MissingTerminator`, `DuplicateValueId`, `UndefinedValue`, `UseBeforeDefinition`, `TypeMismatch`, and `InvalidHostResultCategory`.
- **Deterministic formatting (`format_program`):** Emits stable `bb0:` / `%0` IDs, bit-preserving `f64` constants (`-0.0`, `inf`, `-inf`, `nan` / `nan(0x...)`), and `@start..end` spans.
