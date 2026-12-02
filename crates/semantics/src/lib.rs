//! Semantic analysis for NativeJS (`njc`).
//!
//! Translates a frontend-validated [`njc_frontend::ParsedScript`] into a
//! lifetime-free [`SemanticProgram`], enforcing Week 2 expression typing
//! (`Number` vs. `Undefined`) and host call resolution (`console.log`).
//!
//! ```
//! use njc_diagnostics::{SourceFile, SourceId};
//! use njc_frontend::parse_and_validate;
//! use njc_semantics::{HostBinding, SemanticExpr, SemanticStmt, analyze};
//! use oxc_allocator::Allocator;
//!
//! let allocator = Allocator::default();
//! let source = SourceFile::from_text(
//!     SourceId::new(0),
//!     "hello.js",
//!     "\"use strict\"; console.log(20 + 22);",
//! );
//!
//! let parsed = parse_and_validate(&allocator, &source).expect("valid Week 2 script");
//! let semantic = analyze(&parsed).expect("valid Week 2 semantics");
//! assert_eq!(semantic.statements.len(), 1);
//! assert!(matches!(
//!     &semantic.statements[0],
//!     SemanticStmt::Expr {
//!         expr: SemanticExpr::HostCall {
//!             target: HostBinding::ConsoleLog,
//!             ..
//!         },
//!         ..
//!     }
//! ));
//! ```

#![forbid(unsafe_code)]

mod analyzer;
pub mod model;

pub use analyzer::analyze;
pub use model::{
    HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt, SemanticType,
};
