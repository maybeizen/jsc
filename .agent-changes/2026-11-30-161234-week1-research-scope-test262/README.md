# Week 1 Research: Strict-Script Scope, Node Oracle, and Test262 Conformance

## Summary

- Authored Week 1 research note `docs/research/week-01/strict-scope-and-test262.md` covering the normative ECMAScript edition pin, strict-mode script entry-point contract (verified against Oxc `0.160.0` source), Node.js `v26.13.1` differential oracle pinning and normalization rules, and Test262 conformance harness design.
- Authored proposed ADR `docs/adr/0002-strict-script-scope-and-conformance.md` (`Status: Proposed`, Date `2026-11-30`) following `docs/adr/0000-template.md`.

## Rationale

`GOAL.md` §7, §11, §17, and §19.2 require Week 1 research and an ADR before implementing the frontend validator, differential test harness, or conformance runner. Direct inspection of Oxc `0.160.0` revealed two critical implementation constraints: `SourceType::cjs()` permits non-standard top-level `return` and `new.target` (so `SourceType::script()` must be used instead), and `oxc_parser` does not enforce all strict-mode early errors (such as `with` statements), so `crates/frontend` and `crates/semantics` must enforce them explicitly. Local verification of Node.js `v26.13.1` also confirmed CommonJS wrapper behavior on `.js` files and `console.log(-0)` formatting differences that require `Script`-goal oracle execution and strict normalization rules.

## Affected files

- Created: `docs/research/week-01/strict-scope-and-test262.md`
- Created: `docs/adr/0002-strict-script-scope-and-conformance.md`
- Created: `.agent-changes/2026-11-30-161234-week1-research-scope-test262/README.md`

## Verification

- Verified local Node.js runtime and V8 versions:
  - `node --version` -> `v26.13.1`
  - `node -p "process.versions.v8"` -> `14.6.202.34-node.40`
  - Verified `node -e` and `node` stdin `Script`-goal semantics (`this === globalThis`, top-level `return` syntax error exit `1`), `console.log(-0)` vs `String(-0)`, and uncaught exception / unhandled rejection exit code `1`.
- Verified Oxc `0.160.0` APIs directly in the Cargo registry cache (`oxc_span-0.160.0/src/source_type.rs`, `oxc_parser-0.160.0/src/lib.rs`, `oxc_parser-0.160.0/src/js/statement.rs`, `oxc_parser-0.160.0/src/js/module.rs`, `oxc_ast-0.160.0/src/ast_impl/js.rs`).
- Verified no forbidden files were modified and no `git add`/`git commit` was run via `git status --short`.
- No Rust code was modified; `cargo test` was not required or claimed.

## Outstanding issues

- `ADR 0002` is `Proposed` and awaits maintainer decision on:
  1. Final ECMAScript edition pin (`ECMA-262 2026` 17th ed. vs `ECMA-262 2025` 16th ed.).
  2. Confirming mandatory `"use strict";` directive with no opt-in CLI flag (and adding `"use strict";` when turning the `GOAL.md` §3 snippet into an acceptance fixture).
  3. Confirming `vm.runInNewContext` sandbox runner vs raw `node` stdin for the differential oracle.
  4. Pinning the exact 40-character `tc39/test262` commit SHA when `tests/conformance/` is populated.
- `crates/frontend/tests/toolchain_compat.rs` still uses `SourceType::cjs()` and should be updated to `SourceType::script()` once `ADR 0002` is accepted.
- `docs/adr/README.md`, `docs/compatibility.md`, `docs/testing.md`, and `.nvmrc` were intentionally untouched (forbidden files for this task) and should be updated by the coordinator/integrator after ADR acceptance.
