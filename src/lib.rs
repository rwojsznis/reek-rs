//! `reek-rs`: a Rust port of the reek gem's CLI, a code smell detector for Ruby.
//!
//! The pipeline per source: `source::parse` (Prism, lowered to the gem's AST
//! shape by `ast::lower`) → `context::build` (the gem's context tree) →
//! `detectors` → `SmellWarning`s, sorted and de-duplicated by `examiner`.

// A panicking library is a bug: this crate returns `Result` everywhere.
// Declared here rather than in `Cargo.toml`, because a manifest `[lints]`
// table also covers `tests/`, where a panic *is* the failure report.
// `clippy.toml` exempts the unit tests in `src/`.
#![warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod ast;
pub mod code_comment;
pub mod config;
pub mod context;
pub mod detectors;
pub mod errors;
pub mod examiner;
pub mod report;
pub mod smell_warning;
pub mod source;
