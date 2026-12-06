//! The errors that stop reek from examining one source.
//!
//! ref: lib/reek/errors/*.rb
//!
//! The report command logs each one to stderr and goes on with the next
//! source, as the gem's `LoggingErrorHandler` does. `--todo` stops at the
//! first one instead (accepted diff 12).

use std::fmt;

/// An error examining one source, with the gem's two messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReekError {
    /// The one-line message. ref: errors/base_error.rb#message
    pub message: String,
    /// The message the CLI prints. ref: errors/base_error.rb#long_message
    pub long_message: String,
}

impl ReekError {
    /// An error whose long message is its message.
    pub fn new(message: impl Into<String>) -> ReekError {
        let message = message.into();
        ReekError {
            long_message: message.clone(),
            message,
        }
    }

    /// ref: errors/syntax_error.rb
    pub fn syntax(origin: &str, detail: &str) -> ReekError {
        let message = format!(
            "Source '{origin}' cannot be processed by Reek due to a syntax error in the source file."
        );
        let long_message = format!(
            "!!!\n{message}\n\nThis is a problem that is outside of Reek's scope and should be fixed by you, the\n\
             user, in order for Reek being able to continue.\n\nThings you can try:\n\
             - Check the syntax of the problematic file\n\
             - If the file is not in fact a Ruby file, exclude it in your .reek.yml file\n\n\
             Exception message:\n\n{detail}\n!!!\n"
        );
        ReekError {
            message,
            long_message,
        }
    }

    /// ref: errors/encoding_error.rb
    pub fn encoding(origin: &str, detail: &str) -> ReekError {
        let message = format!(
            "Source '{origin}' cannot be processed by Reek due to an encoding error in the source file."
        );
        let long_message = format!(
            "!!!\n{message}\n\nThis is a problem that is outside of Reek's scope and should be fixed by you, the\n\
             user, in order for Reek being able to continue.\n\nException message:\n\n{detail}\n!!!\n"
        );
        ReekError {
            message,
            long_message,
        }
    }

    /// The source could not be examined for a reason that is not the
    /// source's fault: a detector failed, or the file could not be read.
    ///
    /// ref: errors/incomprehensible_source_error.rb
    pub fn incomprehensible(origin: &str, detail: &str) -> ReekError {
        let message = format!("Source {origin} cannot be processed by Reek.");
        let long_message = format!(
            "!!!\n{message}\n\nThis is most likely a reek-rs bug.\n\n\
             It would be great if you could report it, including the source in question,\n\
             the reek-rs version and this entire error message.\n\nException message:\n\n{detail}\n!!!\n"
        );
        ReekError {
            message,
            long_message,
        }
    }
}

/// An I/O error as Ruby's Errno words it: the system's text, without Rust's
/// "(os error N)".
pub fn io_message(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error ") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

impl fmt::Display for ReekError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ReekError {}
