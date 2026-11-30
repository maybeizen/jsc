# Day 5 Corrective Fixes: Coverage Script Hygiene, Char-Literal Scanning, and ADR 0008 Sync

## Summary

- **`scripts/coverage.sh`:**
  - Added `cargo llvm-cov clean --workspace --locked` immediately before `cargo llvm-cov ... --no-report` in both `--unit` and combined modes so stale `.profraw` files from earlier runs cannot contaminate subsequent reports.
  - Added Rust char and byte-char literal stripping (`'c'`, `'"'`, `'{'`, `'}'`, `'\''`, `'\xHH'`, `'\u{...}'`, `b'"'`) in `strip_rust_comments_and_strings` while preserving Rust lifetimes (`'a`, `'static`).
  - Added `NJC_COVERAGE_REPO_ROOT` override (defaulting to the repository root) so `scripts/test-coverage-gate.sh` can exercise expected-file discovery against isolated synthetic workspaces.
- **`scripts/test-coverage-gate.sh`:**
  - Added 2 regression self-test cases (bringing the suite from 7 to 9 passing cases) verifying that char/byte-char literals (`'"'`, `'{'`, `'}'`, `'\''`, `'\x22'`, `'\u{7b}'`, `b'"'`) combined with lifetimes (`'a`) and `#[cfg(test)]` blocks neither break expected-file discovery nor falsely flag const-only files.
- **`docs/adr/0008-coverage-and-ci-strategy.md`:**
  - Synced `Context`, `Decision`, `Migration`, and `Tests` with Day 4's actual embedded Python 3 raw-count validator, SHA-pinned `taiki-e/install-action` (`cargo-llvm-cov@0.9.2`), `cargo llvm-cov clean --workspace --locked` hygiene, and verified green GitHub Actions run `46529689244` on `origin/dev` (`b8698c8`), while keeping `Status: Proposed` pending maintainer sign-off on branch coverage (Option A vs. Option B).

## Rationale

Independent Day 5 acceptance review identified three real gaps:
1. **HIGH (F1):** Running `./scripts/coverage.sh --unit` after `./scripts/coverage.sh` silently merged stale `.profraw` files from the prior combined run, fabricating `100.00%` unit coverage (including `cli: 3/3` despite 0 unit tests).
2. **MEDIUM (F2):** `strip_rust_comments_and_strings` lacked char-literal handling, meaning Week 2 JS lexer/parser files containing `'"'` or `'{'` could corrupt expected-file discovery.
3. **MEDIUM (arch #68 F4):** `docs/adr/0008-coverage-and-ci-strategy.md` still described pre-Day 4 mutable action tags, unpinned `llvm.sh`, and `--fail-uncovered-*` flags instead of the implemented raw-count validator and verified green CI run `46529689244`.

## Affected files

- Modified: `scripts/coverage.sh`
- Modified: `scripts/test-coverage-gate.sh`
- Modified: `docs/adr/0008-coverage-and-ci-strategy.md`
- Created: `.agent-changes/2026-11-30-225224-day5-fix-coverage-ci/README.md`

## Verification

1. `./scripts/test-coverage-gate.sh` — **exit 0**, **9/9 PASS** (including both new char/byte-char literal + lifetime + `#[cfg(test)]` regression cases).
2. `./scripts/coverage.sh` (combined) — **exit 0**, **COVERAGE GATE PASSED**:
   - `cli`: `3/3` lines, `1/1` functions, `3/3` regions (`miss=0`)
   - `codegen`: `264/264` lines, `35/35` functions, `264/264` regions (`miss=0`)
   - `test-harness`: `1478/1478` lines, `118/118` functions, `1572/1572` regions (`miss=0`)
   - `WORKSPACE`: `1745/1745` lines, `154/154` functions, `1839/1839` regions (`miss=0`); `11/11` expected production files instrumented; `branches: unavailable (requires nightly toolchain)`.
3. `./scripts/coverage.sh --unit` (run immediately after `./scripts/coverage.sh` with zero manual cleanup) — **exit 0**:
   - `cli`: `0/3 (miss=3)` lines, `0/1 (miss=1)` functions, `0/3 (miss=3)` regions
   - `codegen`: `193/264 (miss=71)` lines, `28/35 (miss=7)` functions, `189/264 (miss=75)` regions
   - `test-harness`: `1478/1478 (miss=0)` lines, `118/118 (miss=0)` functions, `1572/1572 (miss=0)` regions
   - `WORKSPACE`: `1671/1745 (miss=74)` lines, `146/154 (miss=8)` functions, `1761/1839 (miss=78)` regions — confirming zero stale `.profraw` contamination.

## Outstanding issues

- `docs/adr/0008-coverage-and-ci-strategy.md` remains `Status: Proposed` awaiting maintainer decision on branch coverage (Option A dedicated pinned-nightly `coverage-branch` CI job vs. Option B documented stable-only limitation).
- Branch coverage remains unavailable on pinned stable `rustc 1.100.1` (`branches: unavailable (requires nightly toolchain)`).
