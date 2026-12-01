# Day 6 License Adoption and Dependency Compatibility Review

> **Disclaimer:** This is an engineering license review conducted to verify SPDX metadata, dependency compatibility, and toolchain licensing against the maintainer's decision to adopt Apache-2.0. It is **not** legal advice.

## 1. Project License Adoption (`Apache-2.0`)

Per the Day 6 maintainer decision, NativeJS (`njc`) adopts the **Apache License, Version 2.0** (`Apache-2.0`).

- **`LICENSE`:** Fetched verbatim from `https://www.apache.org/licenses/LICENSE-2.0.txt` (unmodified official text; appendix boilerplate left unfilled; no `NOTICE` file and no per-file copyright headers added).
  - Size: `11358` bytes (LF line endings, `0` CR characters).
  - SHA-256: `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`
  - Independent comparison (normalized for trailing whitespace and trailing newlines): **byte-for-byte identical** to the `LICENSE-APACHE` files shipped in `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` for `siphasher-1.0.4`, `static_assertions-1.1.0`, `utf8_iter-1.1.0`, and `utf_types-1.0.0`.
- **Workspace Cargo Metadata:**
  - Root `Cargo.toml`: added `license = "Apache-2.0"` under `[workspace.package]`.
  - All 11 workspace crates (`crates/*/Cargo.toml`): added `license.workspace = true` under `[package]` (`publish.workspace = true` retained; no `repository`, `authors`, or `homepage` invented).
  - Verified via `cargo metadata --locked --format-version 1` that all 11 workspace crates report `license: "Apache-2.0"`.
- **`README.md`:** Replaced the placeholder `"Not yet chosen. Do not redistribute until a license is selected."` with a concise `## License` section stating Apache License, Version 2.0 and linking to `LICENSE`.

## 2. Cargo Dependency License Summary

Inspected all **119** locked packages in `Cargo.lock` via `cargo metadata --locked --format-version 1` (**11** workspace crates + **108** external crates):

| Scope | License Expression | Count | Compatibility with `Apache-2.0` Source Distribution |
|---|---|---:|---|
| Workspace | `Apache-2.0` | 11 | Project license |
| External | `MIT OR Apache-2.0` | 51 | Compatible (`Apache-2.0` or `MIT` branch) |
| External | `MIT` | 27 | Compatible (permissive; retain notice on redistribution) |
| External | `Unicode-3.0` | 18 | Compatible (permissive, OSI/FSF-approved; retain notice) |
| External | `Apache-2.0 OR MIT` | 6 | Compatible (`Apache-2.0` or `MIT` branch) |
| External | `(MIT OR Apache-2.0) AND Unicode-3.0` | 2 | Compatible (satisfies both `Apache-2.0` and `Unicode-3.0`) |
| External | `Apache-2.0` | 2 | Compatible (identical license) |
| External | `Apache-2.0/MIT` | 1 | Compatible (legacy slash syntax for `Apache-2.0 OR MIT`) |
| External | `Unlicense OR MIT` | 1 | Compatible (`Unlicense` or `MIT` branch) |
| **Total** | | **119** | **0 incompatible, 0 missing, 0 copyleft** |

### Flagged / Notable External Packages

No packages have missing (`None`), `license-file`-only, custom/unknown, or copyleft (`GPL`, `LGPL`, `AGPL`, `MPL`, `EPL`, `CDDL`) licenses. Every non-trivial or non-`(MIT / Apache-2.0)` expression is called out below:

1. **`Unicode-3.0` (18 crates — ICU4X / Oxc transitive dependencies):**
   - Packages: `icu_collections@2.4.0`, `icu_locale_core@2.4.0`, `icu_locale_fallback@2.4.0`, `icu_locale_fallback_data@2.4.0`, `icu_provider@2.4.0`, `icu_segmenter@2.4.0`, `icu_segmenter_data@2.4.0`, `litemap@0.8.3`, `potential_utf@0.1.6`, `tinystr@0.8.5`, `writeable@0.6.4`, `yoke@0.8.4`, `yoke-derive@0.8.4`, `zerofrom@0.1.8`, `zerofrom-derive@0.1.8`, `zerotrie@0.2.5`, `zerovec@0.11.9`, `zerovec-derive@0.11.7`.
   - Assessment: Permissive license (OSI-approved and FSF-approved, compatible with Apache-2.0). Requires retaining the copyright and permission notice in source or binary redistributions of those components.
2. **`(MIT OR Apache-2.0) AND Unicode-3.0` (2 crates):**
   - Packages: `unicode-id-start@1.5.0`, `unicode-ident@1.0.27`.
   - Assessment: Conjunction (`AND`) requires complying with both `(MIT OR Apache-2.0)` (satisfied by `Apache-2.0`) and `Unicode-3.0` (compatible, notice retention on redistribution).
3. **`Apache-2.0/MIT` (1 crate):**
   - Package: `bytecount@0.6.9`.
   - Assessment: Legacy pre-SPDX-2.0 slash syntax meaning `Apache-2.0 OR MIT`. Compatible via the `Apache-2.0` branch. Note: `cargo-deny` may flag `/` as deprecated SPDX syntax unless normalized or explicitly allowed.
4. **`Unlicense OR MIT` (1 crate):**
   - Package: `memchr@2.8.3`.
   - Assessment: Disjunction (`OR`), satisfied by either `Unlicense` (public-domain dedication) or `MIT`. Compatible.
5. **`Apache-2.0` (2 crates):**
   - Packages: `inkwell@0.11.0`, `inkwell_internals@0.16.0`.
   - Assessment: Identical license to `njc`. Note that `inkwell` binds to system LLVM 23.1 (see §3).

## 3. Non-Cargo Components Review

| Component | Version / Role | License | Linkage / Usage | Compatibility & Notes |
|---|---|---|---|---|
| **LLVM** | `23.1.5` (`llvm-config`) | `Apache-2.0 WITH LLVM-exception` | `njc-codegen` dynamically links `libLLVM` via `inkwell`/`llvm-sys` | Compatible with `Apache-2.0`. The LLVM-exception also permits linking without propagating LLVM's license terms to unrelated code. |
| **clang / GNU binutils / lld** | `clang 23.1.5`, `readelf`, `nm`, `ld` | `Apache-2.0 WITH LLVM-exception` (`clang`/`lld`), `GPL-3.0-or-later` (`binutils`) | Invoked as external subprocesses only (never linked) | Compatible. Process invocation does not trigger copyleft propagation into `njc` or compiled binaries, and `njc` source does not bundle these tools. |
| **glibc** | System C library (`libc.so.6`) | `LGPL-2.1-or-later` (with GCC Runtime Library Exception for CRT startup objects) | Generated Linux x86-64 executables link `libc.so.6` dynamically | Compatible. Dynamic linking against system `glibc` is permitted under LGPL-2.1 §6 without imposing LGPL terms on `njc` or compiled JS programs. (If static linking of `glibc` were ever considered later, LGPL-2.1 §6 relinking requirements would apply.) |
| **Node.js** | `v26.13.1` | `MIT` (plus bundled V8/deps under BSD/MIT) | Differential test oracle only; subprocess in `njc-test-harness` | Compatible. Never linked or distributed with `njc`. |
| **Test262** | Ecma TC39 conformance suite | `BSD-3-Clause` | Not vendored in repository | No current obligation. If vendored or mirrored in Week 2+, retain Ecma's `BSD-3-Clause` copyright notice. |
| **cargo-llvm-cov** | `0.9.2` | `Apache-2.0 OR MIT` | Developer / CI coverage tool only | Compatible. Not a build-time or runtime dependency of `njc`. |

## 4. Risks and Maintainer Follow-Ups

1. **Future binary distribution notice bundling:** Distributing `njc` source code under `Apache-2.0` carries no extra bundling burden today (`Cargo.lock` only references crates.io packages). If prebuilt `njc` binaries are distributed in a future milestone, `Apache-2.0` §4, `MIT`, and `Unicode-3.0` require including third-party copyright/license notices alongside the binary (e.g., generated via `cargo-about`).
2. **`NOTICE` file / copyright headers:** Intentionally omitted for now per Day 6 maintainer decision. Revisit only if/when the maintainer designates copyright holders or upstream attributions requiring a `NOTICE` file.
3. **Test262 vendoring:** Keep Test262 unvendored or ensure its `BSD-3-Clause` notice is preserved if checked into the repo later.

## 5. Proposal: Week 2 `cargo-deny` / License-Allowlist CI Check (GOAL.md §13)

GOAL.md §13 requires the project to *"Track third-party licenses"*.

- **Recommendation:** **Add a lightweight `cargo-deny` (`cargo deny check licenses`) CI job in Week 2** (do not add it in Week 1).
- **Trade-offs:**
  - **Pros:** Automatically gates every PR on license policy before new Week 2+ dependencies (frontend, runtime, GC, async) enter `Cargo.lock`; catches copyleft (`GPL`/`LGPL`/`AGPL`/`MPL`), missing, or non-OSI licenses immediately; adds zero runtime or compile-time overhead to `njc`.
  - **Cons:** Requires maintaining a `deny.toml` allowlist (including `Unicode-3.0` and handling `bytecount@0.6.9`'s legacy `Apache-2.0/MIT` expression), pinning a SHA-pinned CI action or prebuilt binary, and occasional `deny.toml` updates when new permissive licenses (e.g., `BSD-3-Clause`, `ISC`, `Zlib`) are introduced.
- **Suggested Week 2 allowlist baseline:** `Apache-2.0`, `MIT`, `Unicode-3.0`, `Unlicense`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`.

## Appendix: Complete Locked Package Inventory (119 Packages)

| # | Package | Version | Scope | License Expression |
|---:|---|---|---|---|
| 1 | `njc-cli` | `0.0.0` | workspace | `Apache-2.0` |
| 2 | `njc-codegen` | `0.0.0` | workspace | `Apache-2.0` |
| 3 | `njc-diagnostics` | `0.0.0` | workspace | `Apache-2.0` |
| 4 | `njc-frontend` | `0.0.0` | workspace | `Apache-2.0` |
| 5 | `njc-ir` | `0.0.0` | workspace | `Apache-2.0` |
| 6 | `njc-lowering` | `0.0.0` | workspace | `Apache-2.0` |
| 7 | `njc-optimize` | `0.0.0` | workspace | `Apache-2.0` |
| 8 | `njc-runtime` | `0.0.0` | workspace | `Apache-2.0` |
| 9 | `njc-runtime-abi` | `0.0.0` | workspace | `Apache-2.0` |
| 10 | `njc-semantics` | `0.0.0` | workspace | `Apache-2.0` |
| 11 | `njc-test-harness` | `0.0.0` | workspace | `Apache-2.0` |
| 12 | `allocator-api2` | `0.2.21` | external | `MIT OR Apache-2.0` |
| 13 | `anstream` | `1.0.0` | external | `MIT OR Apache-2.0` |
| 14 | `anstyle` | `1.0.14` | external | `MIT OR Apache-2.0` |
| 15 | `anstyle-parse` | `1.0.0` | external | `MIT OR Apache-2.0` |
| 16 | `anstyle-query` | `1.1.5` | external | `MIT OR Apache-2.0` |
| 17 | `anstyle-wincon` | `3.0.11` | external | `MIT OR Apache-2.0` |
| 18 | `anyhow` | `1.0.105` | external | `MIT OR Apache-2.0` |
| 19 | `autocfg` | `1.5.1` | external | `Apache-2.0 OR MIT` |
| 20 | `bitflags` | `2.13.2` | external | `MIT OR Apache-2.0` |
| 21 | `bytecount` | `0.6.9` | external | `Apache-2.0/MIT` |
| 22 | `castaway` | `0.2.4` | external | `MIT` |
| 23 | `cc` | `1.12.0` | external | `MIT OR Apache-2.0` |
| 24 | `cfg-if` | `1.0.5` | external | `MIT OR Apache-2.0` |
| 25 | `clap` | `4.6.10` | external | `MIT OR Apache-2.0` |
| 26 | `clap_builder` | `4.6.10` | external | `MIT OR Apache-2.0` |
| 27 | `clap_derive` | `4.6.9` | external | `MIT OR Apache-2.0` |
| 28 | `clap_lex` | `1.1.2` | external | `MIT OR Apache-2.0` |
| 29 | `colorchoice` | `1.0.5` | external | `MIT OR Apache-2.0` |
| 30 | `compact_str` | `0.10.0` | external | `MIT` |
| 31 | `cow-utils` | `0.1.3` | external | `MIT` |
| 32 | `displaydoc` | `0.2.7` | external | `MIT OR Apache-2.0` |
| 33 | `fastrand` | `2.5.0` | external | `Apache-2.0 OR MIT` |
| 34 | `find-msvc-tools` | `0.1.16` | external | `MIT OR Apache-2.0` |
| 35 | `hashbrown` | `0.17.2` | external | `MIT OR Apache-2.0` |
| 36 | `heck` | `0.5.0` | external | `MIT OR Apache-2.0` |
| 37 | `icu_collections` | `2.4.0` | external | `Unicode-3.0` |
| 38 | `icu_locale_core` | `2.4.0` | external | `Unicode-3.0` |
| 39 | `icu_locale_fallback` | `2.4.0` | external | `Unicode-3.0` |
| 40 | `icu_locale_fallback_data` | `2.4.0` | external | `Unicode-3.0` |
| 41 | `icu_provider` | `2.4.0` | external | `Unicode-3.0` |
| 42 | `icu_segmenter` | `2.4.0` | external | `Unicode-3.0` |
| 43 | `icu_segmenter_data` | `2.4.0` | external | `Unicode-3.0` |
| 44 | `inkwell` | `0.11.0` | external | `Apache-2.0` |
| 45 | `inkwell_internals` | `0.16.0` | external | `Apache-2.0` |
| 46 | `is_terminal_polyfill` | `1.70.2` | external | `MIT OR Apache-2.0` |
| 47 | `itoa` | `1.0.19` | external | `MIT OR Apache-2.0` |
| 48 | `lazy_static` | `1.5.1` | external | `MIT OR Apache-2.0` |
| 49 | `libc` | `0.2.191` | external | `MIT OR Apache-2.0` |
| 50 | `litemap` | `0.8.3` | external | `Unicode-3.0` |
| 51 | `llvm-sys` | `231.0.3` | external | `MIT` |
| 52 | `memchr` | `2.8.3` | external | `Unlicense OR MIT` |
| 53 | `nonmax` | `0.5.5` | external | `MIT OR Apache-2.0` |
| 54 | `num-bigint` | `0.5.1` | external | `MIT OR Apache-2.0` |
| 55 | `num-integer` | `0.1.47` | external | `MIT OR Apache-2.0` |
| 56 | `num-traits` | `0.2.19` | external | `MIT OR Apache-2.0` |
| 57 | `once_cell_polyfill` | `1.70.2` | external | `MIT OR Apache-2.0` |
| 58 | `oxc_allocator` | `0.160.0` | external | `MIT` |
| 59 | `oxc_ast` | `0.160.0` | external | `MIT` |
| 60 | `oxc_ast_macros` | `0.160.0` | external | `MIT` |
| 61 | `oxc_data_structures` | `0.160.0` | external | `MIT` |
| 62 | `oxc_diagnostics` | `0.160.0` | external | `MIT` |
| 63 | `oxc_ecmascript` | `0.160.0` | external | `MIT` |
| 64 | `oxc_estree` | `0.160.0` | external | `MIT` |
| 65 | `oxc_index` | `5.0.1` | external | `MIT` |
| 66 | `oxc_parser` | `0.160.0` | external | `MIT` |
| 67 | `oxc_regular_expression` | `0.160.0` | external | `MIT` |
| 68 | `oxc_span` | `0.160.0` | external | `MIT` |
| 69 | `oxc_str` | `0.160.0` | external | `MIT` |
| 70 | `oxc_syntax` | `0.160.0` | external | `MIT` |
| 71 | `percent-encoding` | `2.3.2` | external | `MIT OR Apache-2.0` |
| 72 | `phf` | `0.14.0` | external | `MIT` |
| 73 | `phf_generator` | `0.14.0` | external | `MIT` |
| 74 | `phf_macros` | `0.14.0` | external | `MIT` |
| 75 | `phf_shared` | `0.14.0` | external | `MIT` |
| 76 | `potential_utf` | `0.1.6` | external | `Unicode-3.0` |
| 77 | `proc-macro2` | `1.0.107` | external | `MIT OR Apache-2.0` |
| 78 | `quote` | `1.0.47` | external | `MIT OR Apache-2.0` |
| 79 | `regex-lite` | `0.1.9` | external | `MIT OR Apache-2.0` |
| 80 | `rustc-hash` | `2.1.3` | external | `Apache-2.0 OR MIT` |
| 81 | `rustversion` | `1.0.23` | external | `MIT OR Apache-2.0` |
| 82 | `semver` | `1.0.28` | external | `MIT OR Apache-2.0` |
| 83 | `seq-macro` | `0.3.6` | external | `MIT OR Apache-2.0` |
| 84 | `serde` | `1.0.229` | external | `MIT OR Apache-2.0` |
| 85 | `serde_core` | `1.0.229` | external | `MIT OR Apache-2.0` |
| 86 | `serde_derive` | `1.0.229` | external | `MIT OR Apache-2.0` |
| 87 | `shlex` | `2.0.1` | external | `MIT OR Apache-2.0` |
| 88 | `siphasher` | `1.0.4` | external | `MIT OR Apache-2.0` |
| 89 | `smallvec` | `1.16.6` | external | `MIT OR Apache-2.0` |
| 90 | `smawk` | `0.3.3` | external | `MIT` |
| 91 | `stable_deref_trait` | `1.2.1` | external | `MIT OR Apache-2.0` |
| 92 | `static_assertions` | `1.1.0` | external | `MIT OR Apache-2.0` |
| 93 | `strsim` | `0.11.1` | external | `MIT` |
| 94 | `syn` | `2.0.119` | external | `MIT OR Apache-2.0` |
| 95 | `syn` | `3.0.10` | external | `MIT OR Apache-2.0` |
| 96 | `synstructure` | `0.14.0` | external | `MIT` |
| 97 | `textwrap` | `0.16.4` | external | `MIT` |
| 98 | `thiserror` | `2.0.21` | external | `MIT OR Apache-2.0` |
| 99 | `thiserror-impl` | `2.0.21` | external | `MIT OR Apache-2.0` |
| 100 | `tinystr` | `0.8.5` | external | `Unicode-3.0` |
| 101 | `unicode-id-start` | `1.5.0` | external | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| 102 | `unicode-ident` | `1.0.27` | external | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| 103 | `unicode-segmentation` | `1.13.3` | external | `MIT OR Apache-2.0` |
| 104 | `unicode-width` | `0.2.3` | external | `MIT OR Apache-2.0` |
| 105 | `utf8_iter` | `1.1.0` | external | `Apache-2.0 OR MIT` |
| 106 | `utf8parse` | `0.2.2` | external | `Apache-2.0 OR MIT` |
| 107 | `utf_types` | `1.0.0` | external | `Apache-2.0 OR MIT` |
| 108 | `windows-link` | `0.2.1` | external | `MIT OR Apache-2.0` |
| 109 | `windows-sys` | `0.61.2` | external | `MIT OR Apache-2.0` |
| 110 | `writeable` | `0.6.4` | external | `Unicode-3.0` |
| 111 | `yoke` | `0.8.4` | external | `Unicode-3.0` |
| 112 | `yoke-derive` | `0.8.4` | external | `Unicode-3.0` |
| 113 | `zerofrom` | `0.1.8` | external | `Unicode-3.0` |
| 114 | `zerofrom-derive` | `0.1.8` | external | `Unicode-3.0` |
| 115 | `zerotrie` | `0.2.5` | external | `Unicode-3.0` |
| 116 | `zerovec` | `0.11.9` | external | `Unicode-3.0` |
| 117 | `zerovec-derive` | `0.11.7` | external | `Unicode-3.0` |
| 118 | `zmij` | `1.0.23` | external | `MIT` |
| 119 | `zmij_ecma` | `1.0.23` | external | `MIT` |
