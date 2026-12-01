# Runtime ABI

The accepted completion and Rust panic-boundary policy is in
[ADR 0005](adr/0005-explicit-completion-propagation.md). The proposed 16-byte
value layout is provisionally accepted pending the Week 2 ABI spike
([ADR 0004](adr/0004-value-representation-and-abi.md)).
[GC and closure design](adr/0006-precise-gc-rooting-and-environments.md) and
[async continuations](adr/0007-async-continuation-design.md) remain provisional.

When defined, this document will specify (with `crates/runtime-abi` as the
single authoritative source):

- ABI version and compatibility policy
- Value layout: size, alignment, tag values, payload encoding, ownership
- Calling convention for runtime calls and dynamic JS calls (receiver, argc)
- Completion/exception propagation across generated frames
- GC safepoints, shadow-stack root frames, and root guard rules
- Callable representation (entry point, environment, metadata)
- Async continuation frame layout
