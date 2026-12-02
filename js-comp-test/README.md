# NativeJS (`njc`) Compiler Playground (`js-comp-test`)

This directory is a dedicated manual development and testing playground for the
NativeJS (`njc`) ahead-of-time JavaScript compiler.

## Directory Layout

```text
js-comp-test/
├── main.js       # Editable strict-mode JS fixture (Week 2 subset)
├── njc.toml      # Proposed/illustrative project config (not yet parsed by njc)
├── README.md     # Playground documentation
└── out/          # Build output directory (ignored by Git except .gitkeep)
    └── .gitkeep
```

## Building `njc`

From the repository root:

```bash
# Debug build
cargo build -p njc-cli --locked

# Release build
cargo build -p njc-cli --release --locked
```

This produces `target/debug/njc` (or `target/release/njc`).

## Verified CLI Commands (Current Status)

As of Week 2 Day 11, `njc` exposes its scaffolded `clap` interface only:

```bash
./target/debug/njc --help       # Exit 0; prints usage and flags
./target/debug/njc -h           # Exit 0; prints short usage
./target/debug/njc --version    # Exit 0; prints "njc 0.0.0"
./target/debug/njc -V           # Exit 0; prints "njc 0.0.0"
./target/debug/njc              # Exit 0; empty output
```

Unknown flags, positional input files (e.g., `njc main.js`), and unimplemented
subcommands (`njc build`, `njc run`, `njc check`) exit with status `2` and print
an argument error to stderr.

## Exercising Native Compilation Today (Day 11 Pipeline)

End-to-end compilation of `"use strict"; console.log(20 + 22);` to a standalone
Linux x86-64 PIE ELF executable (matching Node.js `v26.13.1` with output `42`)
is implemented across `njc-frontend`, `njc-semantics`, `njc-lowering`,
`njc-codegen`, and `njc-runtime`, and can be verified today via:

```bash
cargo test -p njc-test-harness --test native_js_execution --locked
cargo test -p njc-test-harness --test native_js_execution --release --locked
```

## Planned Workflow (Awaiting Day 12 CLI & Config Integration)

The following commands and `njc.toml` configuration loading are **not yet
implemented** and await Day 12 production CLI orchestration:

```bash
# Planned: build using njc.toml in the current directory
cd js-comp-test
njc build
./out/main
# Expected output: 42

# Planned: explicit CLI input and output paths
njc build main.js -o out/main
./out/main
```

### Proposed `njc.toml` Options (Not Yet Operational)

- `project.name`: Playground project name (`"js-comp-test"`).
- `project.entry`: JavaScript entry file path, resolved relative to `njc.toml` (`"main.js"`).
- `build.output-dir`: Output directory for generated artifacts, resolved relative to `njc.toml` (`"out"`).
- `build.output-name`: Output executable filename (`"main"`).
- `build.optimization`: Optimization level (`"0"` for debug/unoptimized).

All generated files placed in `js-comp-test/out/` are ignored by `.gitignore`
while `js-comp-test/out/.gitkeep` remains tracked.
