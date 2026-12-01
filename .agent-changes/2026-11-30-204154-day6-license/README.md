# Day 6 License Adoption & Dependency Review

## Summary

- Added the official, unmodified Apache License 2.0 text at `LICENSE` (fetched from `https://www.apache.org/licenses/LICENSE-2.0.txt`, 11,358 bytes, SHA-256 `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`, no appendix boilerplate or invented copyright/NOTICE).
- Added `license = "Apache-2.0"` to `[workspace.package]` in `Cargo.toml` and `license.workspace = true` to `[package]` in all 11 `crates/*/Cargo.toml` manifests.
- Updated `README.md` `## License` section to state Apache License, Version 2.0 and link to `LICENSE`, removing the `"Not yet chosen"` placeholder.
- Authored `docs/research/week-01/day6-license-review.md` covering all 119 locked Cargo packages (11 workspace + 108 external), non-Cargo toolchain/runtime components, risks/follow-ups, and a Week 2 `cargo-deny` CI proposal.

## Rationale

Implements the Day 6 maintainer decision to adopt `Apache-2.0` as the project license and satisfies GOAL.md §13's requirement to track third-party licenses and verify compatibility before public distribution.

## Affected files

- `LICENSE` (created)
- `Cargo.toml` (modified)
- `crates/cli/Cargo.toml` (modified)
- `crates/codegen/Cargo.toml` (modified)
- `crates/diagnostics/Cargo.toml` (modified)
- `crates/frontend/Cargo.toml` (modified)
- `crates/ir/Cargo.toml` (modified)
- `crates/lowering/Cargo.toml` (modified)
- `crates/optimize/Cargo.toml` (modified)
- `crates/runtime-abi/Cargo.toml` (modified)
- `crates/runtime/Cargo.toml` (modified)
- `crates/semantics/Cargo.toml` (modified)
- `crates/test-harness/Cargo.toml` (modified)
- `README.md` (modified)
- `docs/research/week-01/day6-license-review.md` (created)

## Verification

- `LICENSE` integrity: `11358` bytes, SHA-256 `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`, LF-only; normalized diff (trailing whitespace/newlines) matched `LICENSE-APACHE` in `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/{siphasher-1.0.4,static_assertions-1.1.0,utf8_iter-1.1.0,utf_types-1.0.0}`.
- `cargo metadata --locked --format-version 1`: verified all 11 workspace crates report `Apache-2.0` and audited all 108 external crates (0 missing, 0 copyleft, 0 incompatible).
- `cargo build --workspace --locked`: succeeded (`Finished dev profile [unoptimized + debuginfo] target(s) in 0.24s`).
- `Cargo.lock`: unmodified (`git status --short Cargo.lock` empty).
- `cargo fmt --all --check`: exited 1 due to unformatted edits in `crates/codegen/src/{emit,target}.rs` owned by another Day 6 worker in the shared working copy; no files owned by `license-agent` had formatting issues.

## Outstanding issues

- `cargo fmt --all --check` currently fails on `crates/codegen/src/emit.rs` and `crates/codegen/src/target.rs` (owned by `stabilization-agent`, in progress in the shared working copy).
- Maintainer follow-ups documented in `docs/research/week-01/day6-license-review.md` (Week 2 `cargo-deny` CI check, future binary-release third-party notice bundling, Test262 vendoring policy).
