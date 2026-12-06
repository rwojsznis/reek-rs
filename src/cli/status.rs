//! The exit codes.
//!
//! ref: lib/reek/cli/status.rb

use std::process::ExitCode;

/// No smells found. `--success-exit-code` changes it.
pub(crate) const DEFAULT_SUCCESS_EXIT_CODE: i64 = 0;
/// The tool itself failed: a bad option, a bad configuration file.
pub(crate) const DEFAULT_ERROR_EXIT_CODE: i64 = 1;
/// Smells found. `--failure-exit-code` changes it.
pub(crate) const DEFAULT_FAILURE_EXIT_CODE: i64 = 2;

/// The process exit code for a status, which the OS keeps to 8 bits, as
/// Ruby's `exit(300)` exits 44.
pub(crate) fn exit_code(status: i64) -> ExitCode {
    ExitCode::from(u8::try_from(status.rem_euclid(256)).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_wrap_to_eight_bits() {
        assert_eq!(exit_code(300), ExitCode::from(44));
        assert_eq!(exit_code(-1), ExitCode::from(255));
        assert_eq!(exit_code(2), ExitCode::from(2));
    }
}
