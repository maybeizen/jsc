# NativeJS (`njc`) Compiler Playground (`js-comp-test`)

This directory is a dedicated manual development and testing playground for the
NativeJS (`njc`) ahead-of-time JavaScript compiler.

## Directory Layout

```text
js-comp-test/
├── main.js       # Editable strict-mode JS fixture (Week 2 subset)
├── njc.toml      # Project configuration parsed by `njc`
├── README.md     # Playground documentation
└── out/          # Build output directory (ignored by Git except .gitkeep)
    └── .gitkeep
```

## Building `njc` and `libnjc_runtime.a`

From the repository root:

```bash
# Debug build (produces target/debug/njc and target/debug/libnjc_runtime.a)
cargo build --workspace --locked

# Release build (produces target/release/njc and target/release/libnjc_runtime.a)
cargo build --workspace --release --locked
```

`njc` automatically discovers `libnjc_runtime.a` sitting beside the `njc`
binary (or via `NJC_RUNTIME_ARCHIVE` / `--runtime-archive`).

## Compiling and Running the Playground (Verified)

### Using `njc.toml`

```bash
cd js-comp-test
../target/debug/njc build
./out/main
# Output: 42
```

### Explicit CLI Arguments and Release Optimizations

```bash
cd js-comp-test
../target/release/njc build main.js --release -o out/main
./out/main
# Output: 42
```

### Inspecting Intermediate Output & Checking Without Linking

```bash
cd js-comp-test
../target/debug/njc check
../target/debug/njc build --emit ir
../target/debug/njc build --emit llvm-ir --release
../target/debug/njc build --emit obj -o out/main.o
```

## Configuration (`njc.toml`)

Paths in `njc.toml` are resolved relative to the directory containing
`njc.toml`. Explicit CLI flags (`<INPUT>`, `-o`, `--release`) override values in
`njc.toml`.

- `[project].name`: Optional project name (`"js-comp-test"`).
- `[project].entry`: Required JavaScript entry file (`"main.js"`).
- `[build].output-dir`: Output directory for generated artifacts (default `"out"`).
- `[build].output-name`: Output executable filename (defaults to entry stem).
- `[build].optimization`: `"0"` / `"debug"` (default) or `"2"` / `"release"`.

All generated files placed in `js-comp-test/out/` are ignored by `.gitignore`
while `js-comp-test/out/.gitkeep` remains tracked.
