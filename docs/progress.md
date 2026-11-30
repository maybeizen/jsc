# Progress

## Current state

- **Date:** 2026-11-29
- **Week:** 1 (day 1)
- **Active milestone:** Weeks 1–2 — toolchain spike, workspace, parser, ABI prototype, CLI, CI
- **Milestone gate:** not passed (no native hello-world/arithmetic program yet; ADRs not accepted)

## Completed (with evidence)

- Day-1 scaffold: git repository (`main`, `dev`), pinned toolchain, Cargo
  workspace with the 11 crates from GOAL.md §5, docs skeleton, coverage script,
  CI workflow.
  - `cargo build --workspace`, `cargo test --workspace` (7 tests),
    `cargo fmt --check`, `cargo clippy -D warnings` pass locally.
  - Toolchain compatibility tests pass for Oxc 0.160.0 and Inkwell 0.11.0 /
    LLVM 23.1.5. See ADR-0001 and `docs/research/week-01/toolchain-compat.md`.
- Project rebrand to **NativeJS** (`njc` — Native JavaScript Compiler): updated
  documentation, charter, binary name, and workspace crate prefix from `jsc` to
  `njc`.

## Blockers

- None locally. CI workflow is unverified until pushed to a GitHub remote (no remote configured).

## Deferred / open decisions

- Project license.
- Node.js oracle version, ECMAScript edition, Test262 revision.
- Branch-coverage strategy (nightly required).

## Next authorized tasks

1. ADRs (GOAL.md §17.2): strict-script scope, LLVM backend, value ABI, explicit
   completion propagation, precise GC roots, async continuation design.
2. Parser → LLVM → ELF spike with a tiny arithmetic program and runtime print
   call (GOAL.md §17.3), after the ABI ADR is drafted.
