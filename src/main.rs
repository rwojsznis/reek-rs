//! The `reek-rs` CLI.
//!
//! Everything is under `cli`: the flags, the source locator, the two
//! commands, the exit codes and the printing macros. The reports live in the
//! library (`reek_rs::report`).

// A panic in the CLI is a bug: errors are reported and become exit code 1.
// Declared here rather than in `Cargo.toml`, because a manifest `[lints]`
// table also covers `tests/`, where a panic *is* the failure report.
// `clippy.toml` exempts the unit tests in `src/`.
#![warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod cli;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::run()
}
