//! Native execution, differential, and conformance test harness for NativeJS (`njc`).
//!
//! Provides isolated temporary workspaces, direct (non-shell) subprocess execution
//! with process-group timeout cleanup, ELF native artifact verification, fixture
//! parsing/verification, and pinned Node.js differential oracle support.
//!
//! Node.js may be used as a test oracle only (`GOAL.md` §2, §11).

pub mod artifacts;
pub mod error;
pub mod fixture;
pub mod oracle;
pub mod runner;
pub mod workspace;

pub use artifacts::{ArtifactReport, inspect_native_executable, inspect_object_file};
pub use error::HarnessError;
pub use fixture::{
    ExpectedOutcome, FixtureError, FixtureSpec, parse_fixture_file, parse_fixture_str,
    verify_outcome,
};
pub use oracle::{NodeOracle, NodeVersion, OracleResult, parse_node_version};
pub use runner::{EnvMode, ExecConfig, ExecOutcome, Termination, run_executable};
pub use workspace::TestWorkspace;
