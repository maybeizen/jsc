# Compatibility Matrix

Tracks the supported JavaScript subset (GOAL.md §7). A feature is only
**Supported** when it meets the definition of done (GOAL.md §16) and links to
passing tests.

| Status | Meaning |
|---|---|
| Supported | Implemented, tested (unit + native + differential where applicable), documented |
| Partial | Some documented cases supported; the rest are diagnosed |
| Deferred | In scope, not yet implemented; diagnosed as unsupported |
| Unsupported | Out of scope for v0.1 (GOAL.md §15); diagnosed |
| Not started | No implementation and no diagnostics yet |

The normative reference is [ECMA-262, 17th edition (ECMAScript 2026)](https://262.ecma-international.org/17.0/index.html).
The compiler entry point requires a Use Strict Directive in the script's
directive prologue, as specified in
[ADR 0002](adr/0002-strict-script-scope-and-conformance.md). Week 2 Day 9
implemented the production `njc-frontend` and `njc-diagnostics` crates for
strict-script parsing, early-error validation, and Week 2 syntax subset
classification (see [Day 9 frontend research](research/week-02/day9-frontend-and-oxc.md)).
Week 2 Day 10 implemented `njc-semantics`, `njc-ir`, and `njc-lowering` to
validate and lower the Week 2 numeric arithmetic + `console.log(...)` subset
into verified language IR (see
[Day 10 semantics and IR research](research/week-02/day10-semantics-and-ir.md)).
Week 2 Day 11 implemented production LLVM lowering (`lower_ir_to_module`) and
minimal native runtime operations (`njc_rt_console_log`, `njc_rt_number_exp`),
demonstrating standalone native PIE ELF64 execution of the Week 2 numeric
arithmetic + `console.log(...)` subset matching pinned Node.js `v26.13.1` in
both Debug and Release (see
[Day 11 LLVM lowering and runtime research](research/week-02/day11-llvm-lowering-and-runtime.md)).
Week 2 Day 12 integrated the production compiler driver (`njc-cli`), `njc.toml`
configuration loading, and public CLI commands (`njc build`, `njc check`,
`--emit`, `--release`) over the Day 9–11 frontend, semantic analysis, IR,
LLVM lowering, and runtime pipeline (see
[Day 12 driver and CLI research](research/week-02/day12-compiler-driver-and-cli.md)).
Broader ECMAScript features remain `Not started` below until their respective
milestones land.

| Area | Feature | GOAL.md | Status | Tests |
|---|---|---|---|---|
| Primitives | undefined, null, boolean, Number, String values | §7.1 | Not started | — |
| Primitives | Numeric/string literals, untagged template literals | §7.1 | Not started | — |
| Operators | Unary `+ - ! typeof`, arithmetic `+ - * / % **` | §7.1 | Not started | — |
| Operators | Relational, strict/loose equality, `&& \|\| ??`, `?:` | §7.1 | Not started | — |
| Operators | Assignment and update operators | §7.1 | Not started | — |
| Operators | Bitwise operators | §7.1 | Deferred | — |
| Coercion | ToPrimitive, ToNumber, ToString, ToBoolean | §7.1 | Not started | — |
| Bindings | `let`, `const`, `var`, block scope, TDZ, hoisting | §7.2 | Not started | — |
| Control flow | `if`, `while`, `do/while`, `for`, `break`, `continue`, `return` | §7.2 | Not started | — |
| Control flow | `switch` | §7.2 | Deferred | — |
| Functions | Declarations, expressions, arrows, recursion, arity | §7.3 | Not started | — |
| Closures | Capture by reference, escaping/nested closures, lexical `this` | §7.3 | Not started | — |
| Functions | Method calls with receiver binding | §7.3 | Not started | — |
| Strings | UTF-16 semantics, length, indexing, concat, comparison | §7.4 | Not started | — |
| Strings | slice, substring, includes, indexOf, charAt, charCodeAt | §7.4 | Not started | — |
| Arrays | Literals, indexing, length, holes, push/pop/slice/join | §7.5 | Not started | — |
| Arrays | map, filter, forEach | §7.5 | Deferred | — |
| Objects | Literals, computed keys, property access, prototype lookup | §7.6 | Not started | — |
| Objects | Object.keys, Object.create, Object.getPrototypeOf | §7.6 | Not started | — |
| Errors | `throw`, `try/catch/finally`, Error/TypeError/ReferenceError/RangeError | §7.7 | Not started | — |
| Promises | Promise state, executor, resolve/reject, then/catch | §7.8 | Not started | — |
| Async | `async` functions and `await` | §7.8 | Not started | — |
| Async | Promise.all, finally | §7.8 | Deferred | — |
| Host | `console.log` | §8.3 | Not started | — |
| Modules | ES modules | §7 | Deferred | — |
