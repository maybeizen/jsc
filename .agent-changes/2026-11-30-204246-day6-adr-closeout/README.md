# Day 6: ADR Closeout, Version Verification, and Panic Boundary Revision

## Summary

- Verified all referenced toolchain and spec versions (`ECMA-262 2026` 17th Edition June 2026, Node.js `v26.13.1` Lithium LTS, Rust `1.100.1`, Oxc `=0.160.0`, Inkwell `=0.11.0`, `llvm-sys 231.0.3`, LLVM/clang `23.1.5`) in `docs/research/week-01/day6-adr-closeout.md`.
- Created `.nvmrc` (`v26.13.1`), verified with `nvm_rc_version`, and notified `@branch-ci-agent`.
- Standardized the 4-state status vocabulary and `## Acceptance record` sections across `docs/adr/0000-template.md`, `0001`–`0007`, and `docs/adr/README.md`.
- Updated `ADR-0002` and `GOAL.md` §3 for explicit leading `"use strict";` directive requirement with no CLI opt-in.
- Revised `ADR-0005` (OM1) to mandate `std::panic::catch_unwind` at every `extern "C"` runtime boundary on a `panic = "unwind"` workspace, backed by empirical Rust 1.100.1 / edition 2024 experiments in `/tmp/njc-adr/panic-exp`, plus documented limitations, `-lgcc_s` unwind requirements (`ADR-0003`), and runtime-state safety.
- Updated `ADR-0004` (raw IEEE-754 NaN bit preservation, `≤2` by-value `JsValue` params after `ctx`, raw-bit `PartialEq`/`Eq` vs JS `===`), `ADR-0003` (provisional static-runtime-linkage items OM4), and `ADR-0006`/`ADR-0007` (`Proposed (Provisional)` + `Known open issues`).
- Completed cross-ADR consistency pass across `0001`–`0008`, `docs/runtime-abi.md`, and `docs/compatibility.md`.

## Rationale

Close out Week 1 ADRs against maintainer decisions, eliminate the `panic = "abort"` vs `catch_unwind` ambiguity in `ADR-0005`, pin the Node.js oracle in `.nvmrc`, and verify all external spec/toolchain references.

## Affected files

- `.nvmrc` (created)
- `GOAL.md` (modified §3 snippet)
- `docs/research/week-01/day6-adr-closeout.md` (created)
- `docs/adr/0000-template.md` (modified)
- `docs/adr/0001-toolchain-and-dependency-pins.md` (modified)
- `docs/adr/0002-strict-script-scope-and-conformance.md` (modified)
- `docs/adr/0003-llvm-backend-and-elf-linking.md` (modified)
- `docs/adr/0004-value-representation-and-abi.md` (modified)
- `docs/adr/0005-explicit-completion-propagation.md` (modified)
- `docs/adr/0006-precise-gc-rooting-and-environments.md` (modified)
- `docs/adr/0007-async-continuation-design.md` (modified)
- `docs/adr/README.md` (modified)
- `.agent-changes/2026-11-30-204246-day6-adr-closeout/README.md` (created)

## Verification

- `curl` + `search_web`: confirmed ECMA-262 2026 (17th Edition, June 2026) published at `ecma-international.org` and `tc39.es/ecma262/2026/`; confirmed `v26.13.1` in `nodejs.org/dist/index.json` (`lts: "Lithium"`).
- `nvm_rc_version` in `/tmp/njc-adr`: confirmed `.nvmrc` (`v26.13.1`) parses cleanly.
- `/tmp/njc-adr/panic-exp` (`rustc 1.100.1`, edition 2024): verified all 5 panic-boundary cases (escaping `extern "C"` aborts `exit=134`; `catch_unwind` returns `3` with `exit=0`; `-C panic=abort` aborts `exit=134` and breaks `#[should_panic]` tests `exit=101`; `Drop` double-panic aborts `exit=134`; `&mut` requires `AssertUnwindSafe` `E0277`).
- `grep -rn 'panic = "abort"\|Option B\|ldd' docs/adr/...`: no stale plan statements in owned ADRs.

## Outstanding issues

- Unowned files with remaining Week 1 placeholders/inconsistencies reported to `@coordinator`: `docs/adr/0008-coverage-and-ci-strategy.md` (owned by `branch-ci-agent`), `docs/research/week-01/runtime-abi-gc-async.md` (line 233), `docs/compatibility.md` (lines 15–16), and `docs/runtime-abi.md` (Week 1 placeholder).
- Week 2 test-only FFI panic hook verification remains unverified until a runtime exists.
