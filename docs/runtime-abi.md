# Runtime ABI

> **Not yet defined.** The value representation, calling convention, completion
> propagation and GC rooting protocol are pending ADRs (GOAL.md §8.1, §17.2).
> Nothing in this document is normative until those ADRs are accepted.

When defined, this document will specify (with `crates/runtime-abi` as the
single authoritative source):

- ABI version and compatibility policy
- Value layout: size, alignment, tag values, payload encoding, ownership
- Calling convention for runtime calls and dynamic JS calls (receiver, argc)
- Completion/exception propagation across generated frames
- GC safepoints, shadow-stack root frames, and root guard rules
- Callable representation (entry point, environment, metadata)
- Async continuation frame layout
