# Rebrand Rust Workspace Crates and CLI Binary to NativeJS (`njc`)

## Summary

Renamed all 11 workspace packages from `jsc-*` to `njc-*` (`njc-cli`, `njc-frontend`, `njc-semantics`, `njc-ir`, `njc-lowering`, `njc-optimize`, `njc-codegen`, `njc-runtime-abi`, `njc-runtime`, `njc-diagnostics`, `njc-test-harness`), renamed the CLI binary from `jsc` to `njc`, updated CLI metadata, doc comments, and integration tests to refer to NativeJS (`njc`) — Native JavaScript Compiler, and regenerated `Cargo.lock`.

## Rationale

Aligns all Rust workspace packages, the compiler binary, CLI output, and integration tests with the project rebrand to NativeJS (`njc`).

## Affected files

- `Cargo.lock` — regenerated with `njc-*` workspace package entries (no external dependency version changes)
- `crates/cli/Cargo.toml` — renamed package to `njc-cli`, updated description, renamed `[[bin]]` to `njc`
- `crates/cli/src/main.rs` — updated module/struct doc comments and `#[command(name = "njc", version, about)]`
- `crates/cli/tests/cli.rs` — updated `CARGO_BIN_EXE_njc`, helper `njc()`, version assertion (`njc 0.0.0`), and doc comments
- `crates/codegen/Cargo.toml` — renamed package to `njc-codegen`
- `crates/diagnostics/Cargo.toml` — renamed package to `njc-diagnostics`
- `crates/frontend/Cargo.toml` — renamed package to `njc-frontend`
- `crates/ir/Cargo.toml` — renamed package to `njc-ir`
- `crates/lowering/Cargo.toml` — renamed package to `njc-lowering`
- `crates/optimize/Cargo.toml` — renamed package to `njc-optimize`
- `crates/runtime-abi/Cargo.toml` — renamed package to `njc-runtime-abi`
- `crates/runtime/Cargo.toml` — renamed package to `njc-runtime`
- `crates/semantics/Cargo.toml` — renamed package to `njc-semantics`
- `crates/test-harness/Cargo.toml` — renamed package to `njc-test-harness`

## Verification

- `grep -rn -i "jsc" Cargo.toml crates/` — exit 0, no matches
- `grep -n "jsc" Cargo.lock` — exit 0, no matches
- `cargo fmt --all --check` — exit 0, clean
- `cargo clippy --workspace --all-targets -- -D warnings` — exit 0, 0 warnings across all 11 `njc-*` crates
- `cargo test --workspace` — exit 0, all 7 integration tests passed (`njc-cli` 3 passed, `njc-codegen` 2 passed, `njc-frontend` 2 passed)
- `cargo build --workspace --release` — exit 0, built all 11 `njc-*` crates
- `./target/debug/njc --version` — output `njc 0.0.0`
- `./target/release/njc --version` — output `njc 0.0.0`

## Outstanding issues

None. Edits are left unstaged pending coordinator commit coordination.
