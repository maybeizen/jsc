# Rebrand documentation and charter to NativeJS (`njc`)

## Summary

Rebranded the project documentation, charter, ADR, progress log, and week-1 research note from the placeholder name `jsc` to **NativeJS** (`njc` — Native JavaScript Compiler):

- Updated `README.md` title and intro to `NativeJS (njc) — Native JavaScript Compiler` and removed the placeholder-name caveat.
- Updated `GOAL.md` title and section 10 CLI narrative to document `njc` (NativeJS) as the chosen CLI binary and shorthand name (alongside the `njc` CLI command examples).
- Updated `docs/progress.md` to record the rebrand under completed work and removed the deferred project/binary naming decision.
- Updated `docs/adr/0001-toolchain-and-dependency-pins.md` to reference the `njc` compiler binary.
- Annotated the historical `ldd target/debug/jsc` line in `docs/research/week-01/toolchain-compat.md` to note the subsequent rebrand to `njc` without altering the recorded command output.
- Audited `docs/compatibility.md`, `docs/runtime-abi.md`, `docs/testing.md`, `docs/adr/README.md`, `scripts/coverage.sh`, and `.github/workflows/ci.yml`; confirmed no `jsc` or old-name references were present.

## Rationale

`jsc` was a placeholder name that conflicted with JavaScriptCore tooling. Adopting **NativeJS** with the `njc` shorthand/binary/crate prefix resolves the naming collision and establishes the project's identity consistently across documentation and charter materials.

## Affected files

- Modified: `README.md`
- Modified: `GOAL.md`
- Modified: `docs/progress.md`
- Modified: `docs/adr/0001-toolchain-and-dependency-pins.md`
- Modified: `docs/research/week-01/toolchain-compat.md`
- Created: `.agent-changes/2026-11-29-223409-rebrand-docs-nativejs/README.md`

## Verification

- Ran `grep -rn -i "jsc\|javascriptcore\|placeholder" README.md GOAL.md docs/ scripts/ .github/`:
  - Only intentional references remain: `GOAL.md:17` (non-embedding principle mentioning JavaScriptCore), `GOAL.md:19` (no placeholder implementations), `GOAL.md:174` (explaining `njc` avoids JavaScriptCore's `jsc`), `docs/progress.md:20` (recording the rebrand from `jsc` to `njc`), and `docs/research/week-01/toolchain-compat.md:40` (historical `ldd target/debug/jsc` output with rebrand note).
- Inspected `git diff -- README.md GOAL.md docs/ scripts/ .github/` to confirm all changes are scoped strictly to documentation/charter files and no technical requirements, milestones, or policies were altered.
- Left edits unstaged per coordinator instructions (to avoid git lock races with `crates-rebrand`).

## Outstanding issues

- Workspace crate/binary rebrand (`Cargo.toml`, `Cargo.lock`, `crates/**`) is owned separately by `crates-rebrand`.
- Changes are intentionally left unstaged for coordinated commit after all rebrand workers finish.
