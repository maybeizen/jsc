# Day 12 coordinator closeout: production compiler pipeline and public CLI

## Summary

Integrated the complete Week 2 Day 12 production compilation pipeline and public
`njc` CLI across parallel Swarm subagents:
- `crates/cli/src/config.rs`: zero-dependency strict `njc.toml` parser, config
  discovery, and config-relative path resolution (Agent B).
- `crates/cli/src/driver.rs`: `clap`-free production orchestration pipeline
  (`SourceFile` -> `njc-frontend` -> `njc-semantics` -> `njc-lowering` ->
  `njc-ir::verify_program` -> `njc-codegen::lower_ir_to_module` ->
  `compile_module_to_object` -> runtime archive discovery ->
  `link_runtime_executable` -> failure-safe staging publication) (Agent A/C).
- `crates/cli/src/{cli,lib,main}.rs`: public `njc build` (`[INPUT]`, `-o`,
  `--release`, `--emit exe|ir|llvm-ir|obj`, `--config`, `--runtime-archive`,
  `--profiler-archive`) and `njc check` subcommands with exit codes `0/1/2/3`.
- `crates/cli/tests/{cli,cli_e2e}.rs`: public CLI E2E acceptance, Node.js
  `v26.13.1` differential tests, invalid/unsupported rejection + stale output
  cleanup, concurrent builds with spaces, and instrumented subprocess coverage
  (Agent E + `hard_link` fix eliminating Linux `ETXTBSY` race).
- Updated `README.md`, `js-comp-test/{njc.toml,README.md}`, `docs/progress.md`,
  `docs/compatibility.md`, and recorded `docs/research/week-02/day12-compiler-driver-and-cli.md`.

## Rationale

Deliver NativeJS's first public-facing end-to-end compilation milestone:
compiling strict-mode JavaScript (`js-comp-test/main.js`) through `njc build`
into a standalone Linux x86-64 PIE ELF executable printing `42` with zero JS
engine, Node.js, or LLVM runtime dependencies.

## Affected files

- `Cargo.lock`
- `crates/cli/Cargo.toml`
- `crates/cli/src/{lib,main,cli,config,driver}.rs`
- `crates/cli/tests/{cli,cli_e2e}.rs`, `crates/cli/tests/unit/{cli,config,driver}.rs`
- `js-comp-test/{njc.toml,README.md}`
- `README.md`
- `docs/{progress,compatibility}.md`
- `docs/research/week-02/day12-compiler-driver-and-cli.md`
- `.agent-changes/2026-12-01-220600-day12-project-config/README.md`
- `.agent-changes/2026-12-01-220610-day12-compiler-driver/README.md`
- `.agent-changes/2026-12-01-221700-day12-cli-e2e-tests/README.md`

## Verification

- Live playground demo: `cd js-comp-test && ../target/debug/njc build && ./out/main` -> `42` (exit `0`); `../target/release/njc build main.js --release -o out/main-rel && ./out/main-rel` -> `42` (exit `0`).
- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
- `cargo build --workspace --locked` and `cargo build --workspace --release --locked`: pass
- `cargo test --workspace --locked`: 209 passed, 0 failed, 0 ignored (+ 2 doctests)
- `cargo test --workspace --release --locked -p njc-cli -p njc-codegen -p njc-runtime -p njc-test-harness`: pass
- `./scripts/test-coverage-gate.sh`: 20/20 self-tests pass
- `./scripts/coverage.sh`: 3748/3748 lines, 377/377 functions, 3642/3642 regions (miss=0 across 32 files)
- `./scripts/coverage.sh --branch` (`nightly-2026-11-25`): 3748/3748 lines, 377/377 functions, 3642/3642 regions, 496/496 branches (miss=0)

## Outstanding issues

- `njc run` subcommand, broader differential conformance suite (Day 13), and
  formal Week 2 acceptance (Day 14) remain scheduled for subsequent days.
