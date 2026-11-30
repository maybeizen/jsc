//! Conservative language-level IR transformations.
//!
//! Must never remove operations that may throw, call user code, mutate state, or reorder effects (GOAL.md §9).
//!
//! No functionality yet; see `docs/progress.md`.
