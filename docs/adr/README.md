# ADR Index

Architecture decision records (`GOAL.md` §14). Copy [`0000-template.md`](0000-template.md) to start a new one.

## Status Vocabulary

- `Accepted` — maintainer-approved, no pending conditions.
- `Accepted (provisional elements: ...)` — core accepted; listed elements remain provisional.
- `Provisionally Accepted (contingent on: ...)` — approved, final acceptance contingent on named evidence.
- `Proposed (Provisional)` — NOT accepted; stays provisional until a named milestone.

## Index

| ADR | Title | Status | Provisional / Contingent |
|---|---|---|---|
| [0001](0001-toolchain-and-dependency-pins.md) | Toolchain and dependency pins | `Accepted` | — |
| [0002](0002-strict-script-scope-and-conformance.md) | Strict-script scope, Node differential oracle, and Test262 conformance | `Accepted (provisional elements: ...)` | Exact Test262 commit SHA, Test262 harness implementation (Week 15) |
| [0003](0003-llvm-backend-and-elf-linking.md) | LLVM backend code generation and ELF linking | `Accepted (provisional elements: ...)` | Day 8 verified GNU static runtime and profiler linkage. Maintainer confirmation pending |
| [0004](0004-value-representation-and-abi.md) | Value Representation and C-Compatible ABI | `Provisionally Accepted (contingent on: ...)` | Day 8 verified debug and optimized native calls. Maintainer confirmation pending |
| [0005](0005-explicit-completion-propagation.md) | Explicit Completion and Exception Propagation | `Accepted` | Day 8 generated-frame panic verification passed |
| [0006](0006-precise-gc-rooting-and-environments.md) | Precise GC Rooting and Closure Environments | `Proposed (Provisional)` | Empirical GC/closure evidence (Week 2 ABI spike & Week 9 GC stress) |
| [0007](0007-async-continuation-design.md) | Native Async Continuation Design | `Proposed (Provisional)` | Async milestones (Weeks 17–22) |
| [0008](0008-coverage-and-ci-strategy.md) | Coverage and CI strategy | `Accepted` | — (Option A: pinned-nightly branch-coverage job) |
