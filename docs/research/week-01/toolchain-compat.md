# Week 1 research: toolchain compatibility

Recorded 2026-11-29 on the development host. Values are copied from actual
command output.

## Host

| Command | Output |
|---|---|
| `/etc/os-release` | CachyOS Linux, x86-64 |
| `rustc --version` | `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| `cargo --version` | `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| `rustc -vV \| grep LLVM` | `LLVM version: 23.1.5` |
| `llvm-config --version` | `23.1.5` |
| `llvm-config --shared-mode` | `shared` |
| `llvm-config --link-static --libs core` | `error: missing: /usr/lib/libLLVMTargetParser.a` (static libs absent) |
| `ls /usr/lib/libLLVM*.so*` | `libLLVM-23.so`, `libLLVM.so`, `libLLVM.so.23.1` |
| `clang --version` | `clang version 23.1.5` |
| `node --version` | `v26.13.1` |

## Crates (crates.io, queried 2026-11-29)

| Crate | Version | Facts |
|---|---|---|
| inkwell | 0.11.0 (2026-10-20) | features include `llvm23-1`, `llvm23-1-prefer-dynamic`, `llvm23-1-force-static`, ... |
| llvm-sys | 231.0.3 (2026-11-27) | LLVM 23.1 bindings; `rust_version` 1.65 |
| oxc_parser | 0.160.0 (2026-11-23) | `rust_version` 1.98.0 |
| cargo-llvm-cov | 0.9.2 | branch coverage (`--branch`) requires nightly per upstream docs |

## Spike results

- `cargo build --workspace` with Oxc + Inkwell as regular dependencies: success.
  Cargo 1.100 warns on unused dependencies (`cargo::unused_dependencies`) and
  unused workspace dependencies, so the deps were moved to
  `[dev-dependencies]` and exercised by `toolchain_compat` tests instead of
  suppressing the warning.
- Oxc 0.160 API: `Parser::new(&allocator, src, SourceType::cjs()).parse()`
  returns `ParserReturn { program, diagnostics, .. }` (no `errors` field).
- `ldd` on the codegen compat test binary: `libLLVM.so.23.1 => /usr/lib/libLLVM.so.23.1`.
- `ldd target/debug/jsc`: no LLVM (cli does not depend on codegen yet). *(Note: the compiler binary was subsequently rebranded from `jsc` to `njc`.)*

## Unresolved

- Pin the Node.js version used as differential oracle (host has v26.13.1).
- Pin the ECMAScript edition and Test262 revision.
- Decide on branch-coverage strategy (nightly job vs. documented limitation).
- CI LLVM 23 installation is unverified until the workflow runs on GitHub.
