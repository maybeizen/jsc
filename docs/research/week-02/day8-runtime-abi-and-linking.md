# Day 8 runtime ABI and native static linking

Recorded December 1, 2026. The implementation baseline was
`2762d6d8da9f5adfaa7587aa7fbafc33119a55e1` on `dev`. Consulted
`GOAL.md`, both repository agent rules, the Week 1 acceptance record,
the ABI and testing guides, ADRs 0003–0006 and 0008, and the Week 1
[ELF](../week-01/llvm-object-and-elf.md) and
[runtime ABI](../week-01/runtime-abi-gc-async.md) research.

## ABI observations

The System V AMD64 ABI classifies each eightbyte of the 16-byte
`{ u64, u64 }` C-layout aggregate as INTEGER. Integer arguments occupy
`rdi`, `rsi`, `rdx`, `rcx`, `r8`, and `r9` in order, scalar binary64
arguments use SSE registers, and the two INTEGER return parts use
`rax` and `rdx`. The SysV entry rule aligns the stack above the return
address on a 16-byte boundary. These rules apply to the full signature.
An explicit aligned output pointer and scalar status carry fallible results.
[System V AMD64 psABI §3.2](https://gitlab.com/x86-psABIs/x86-64-ABI/-/blob/master/x86-64-ABI/low-level-sys-info.tex)

Rust verified size 16, alignment 8, and offsets 0 and 8. The Inkwell
fixture exercised a pointer, integer, and binary64 scalar, two tagged
arguments, an aggregate return, and an out-parameter call whose status
argument spills after the six INTEGER argument registers fill. With
generated codegen at O0 and O2 (and corresponding Rust dev and release
archives), native tests passed exact binary64 bit round trips for zeros,
finite values, infinities, and two different NaNs. Boolean, undefined,
null, empty, and reserved tag bit patterns also survived transport. The
numeric accessor rejects non-number tags. The probe is testing ABI
transport and does not validate JavaScript semantics. Raw NaN preservation
is an internal property.

The production startup function returns 0 for ABI version 1 and 3 for a
mismatch. A test-only Rust object supplies the remaining callable probes.
The generated caller checks normal, throw, unsupported, and internal
statuses, checks caller storage, and maps an unexpected status to 3.
Panic tests execute in separate processes. A Rust unwind caught inside the
C entry point returns 3 to the generated caller, which exits with the same
status without cleanup or further runtime access. Process aborts and
double panics during cleanup are outside the recovery contract.
[Rust catch_unwind documentation](https://doc.rust-lang.org/std/panic/fn.catch_unwind.html)

## Archive selection and ELF evidence

The dependency direction is codegen and runtime to runtime-abi. The
runtime archive has no compiler or frontend dependencies. Run Cargo with
`--locked -p njc-runtime --target x86_64-unknown-linux-gnu` and an explicit
target directory and profile. Cargo writes `libnjc_runtime.a` under
`<target-dir>/x86_64-unknown-linux-gnu/{debug,release}/`. The linker library
takes the path explicitly. It does not search the user's home directory
or invoke Cargo. The integration fixture builds only the runtime package
in its own target directory, outside the parent Cargo lock and separately
for each variant. Cargo also builds the Rust metadata needed for the
verification-only probe object. No build script recursively invokes Cargo.
[Rust linkage reference](https://doc.rust-lang.org/reference/linkage.html)

The explicit Clang/GNU BFD command places the PIC generated objects first,
followed by the runtime archive, optional profiler runtime, and native
system libraries. The native library order is
`-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`, as observed with
`rustc --print native-static-libs`. The regular ar header rejects objects
passed in place of archives and thin archives. The GNU marker requirement
checks the current versioned symbol in the link inputs. It does not
authenticate the origin of an input archive. The startup version check is
independent of the marker. Invalid input, missing input, missing marker,
and wrong machine architecture are regression cases. Repeated linking of
the same inputs produces byte-identical ELF output.

Static inspection verified ELF64, x86-64, ET_DYN, the PIE dynamic flag, and
`/lib64/ld-linux-x86-64.so.2`. The instrumented debug artifacts showed
`libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, and `ld-linux-x86-64.so.2`
as DT_NEEDED. `nm -n` showed defined `njc_rt_init`, the version marker,
the test probe, and the profiler runtime. Each fixture moves the output
into a second workspace, removes the original build directory and
archive, then runs it with a clean environment. The normal run exits 0.
Version mismatch, caught panic, and an invalid completion each exit 3.
The first two emit their expected diagnostics. No Node or LLVM dynamic
library is loaded by the generated program.

## Instrumentation

A scratch instrumented Rust static archive linked against a PIC Clang
object executed successfully but wrote no profile. With the matching
Rust target's `libprofiler_builtins-*.rlib` added after the archive and
`--require-defined=__llvm_profile_runtime`, it wrote a valid `.profraw`.
GNU BFD accepts `--require-defined`. LLD 23 rejects the option. The
approved path uses GNU BFD. A separate system `libclang-rt` install was
unnecessary with the two pinned Rust toolchains.
[Rust instrumentation guide](https://doc.rust-lang.org/rustc/instrument-coverage.html)

The native integration repeats the experiment with the actual runtime
archive. Stable uses LLVM 23.1.5, and `nightly-2026-11-25` uses LLVM
23.1.6 with `-Z coverage-options=branch`. Both use the Rust compiler's
`-C instrument-coverage`, with tooling taken from the matching sysroot.
The two archive profiles each generate four independent child profiles
with `%p-%m`. Native-only merging verifies `njc_rt_init` ran four times
per executable. `llvm-cov export` using the retained ELF confirms
attribution to `crates/runtime/src/lib.rs`. Coverage tests give
cargo-llvm-cov 0.9.2 those profiles and separate mapping ELF files.
Stable and nightly have isolated target trees. The coverage runner
removes raw profiles, mapping ELFs, and the current mode's exports
before collection, including when a subsequent Cargo command fails.

Coverage source discovery now recognizes raw function identifiers and
nested generic parameters, ignores file-level `cfg(test)` sources,
and ignores declaration-only functions. The scanner is limited to a
source heuristic. Extend its probes when other Rust syntax affects
instrumentation inventory. Reported coverage measures Rust source.
LLVM-generated instructions are checked by the native fixture.

The ABI and linker evidence is ready for maintainer review. GC roots and
closure ownership, linked runtime packaging, future engine-facing panic
paths, and automatic nightly CI activation remain tracked separately.

## Clean-checkout verification

The accepted Week 1 revision passed the same locked debug build, release
build, format, Clippy, and workspace-test checks. Its 82 tests and 14 gate
self-tests passed. Stable combined counts were 986/986 lines, 108/108
functions, and 910/910 regions. Nightly matched these counts and measured
100/100 branches. Independent local verification preserved the accepted
baseline and the CI evidence from the Week 1 review.

The Day 8 implementation was tested from a new detached worktree at
`d1c4346fd00fc7b1de21bc47464f65c27220cbfb` with a fresh target directory.
The pinned stable toolchain was Rust 1.100.1, LLVM/Clang 23.1.5, and
cargo-llvm-cov 0.9.2. The committed manifest and lock changes add only
internal workspace dependency edges.

| Command | Exit | Result |
|---|---:|---|
| `cargo fetch --locked` | 0 | Locked dependencies resolved |
| `cargo fmt --all --check` | 0 | Formatting passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | Passed |
| `cargo build --workspace --locked` | 0 | Debug passed |
| `cargo build --workspace --release --locked` | 0 | Release passed |
| `cargo test --workspace --locked` | 0 | 93 passed, 62 unit and 31 integration |
| `cargo test --workspace --release --locked --test native_elf_poc --test native_compilation_spike --test native_spike_harness --test native_runtime_abi` | 0 | All 19 native tests passed |
| `cargo test -p njc-test-harness --test native_runtime_abi --locked` | 0 | Both focused native ABI tests passed |
| `bash -n scripts/coverage.sh` and `bash -n scripts/test-coverage-gate.sh` | 0 each | Shell syntax passed |
| `./scripts/test-coverage-gate.sh` | 0 | All 20 passed |
| `./scripts/coverage.sh --unit` before and after combined | 0 each | Byte-identical report-only results |
| `./scripts/coverage.sh` twice | 0 each | Stable raw gate passed twice |
| `./scripts/coverage.sh --branch` twice | 0 each | Nightly raw gate passed twice |
| `./scripts/coverage.sh --check-json target/llvm-cov/summary.json` | 0 | Stable JSON gate |
| `./scripts/coverage.sh --branch --check-json target/llvm-cov-branch/summary.json` | 0 | Nightly JSON gate |

Both combined repeats started with deliberately invalid old profiles and
stale mapping files and removed both. Each combined summary matched its
first run byte for byte. The final source trees were clean.

| Crate | Stable unit lines | Unit functions | Unit regions | Combined lines | Combined functions | Combined regions | Nightly branches |
|---|---:|---:|---:|---:|---:|---:|---:|
| cli | 0/3 | 0/1 | 0/3 | 3/3 | 1/1 | 3/3 | 0/0 |
| codegen | 288/326 | 39/46 | 258/296 | 326/326 | 46/46 | 296/296 | 24/24 |
| runtime | 23/23 | 4/4 | 20/20 | 23/23 | 4/4 | 20/20 | 2/2 |
| runtime-abi | 11/11 | 2/2 | 8/8 | 11/11 | 2/2 | 8/8 | 2/2 |
| test-harness | 762/762 | 79/79 | 719/719 | 762/762 | 79/79 | 719/719 | 88/88 |
| **Workspace** | **1084/1125** | **124/132** | **1005/1046** | **1125/1125** | **132/132** | **1046/1046** | **116/116** |

Stable and nightly combined line, function, and region counts agreed for
all 13 executable production source files. Branch measurement is only
available on the nightly pin. The report-only gaps are chiefly the
executable CLI entry point, archive validation and error diagnostics,
and real driver exit and artifact behavior exercised by native integration.
No Test262 or JavaScript compiler conformance run applies to this spike.

## Disposition

**DAY 8 COMPLETE — READY FOR DAY 9 AUTHORIZATION.** The Day 8 implementation
and verification are local. The origin remains on the accepted Week 1
revision and Day 8 CI has not run remotely. Maintainer confirmation of
the empirically verified ABI and GNU linker details is recorded as
pending in the ADRs. The next authorized batch can define source spans
and diagnostics and start the strict-script adapter. Its entry point
should consume the approved archive and ABI contract. Wait for explicit
authorization before beginning that batch.
