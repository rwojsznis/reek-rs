//! Every write the CLI makes, and the macros the commands write through.

/// Writes to stdout, with a closed pipe treated as the end of the output.
///
/// `print!` panics when the write fails, and a reader that quits early
/// (`reek-rs lib | head`) closes the pipe under the writer. Rust ignores
/// `SIGPIPE`, so that write comes back as `ErrorKind::BrokenPipe`; restoring
/// the default handler needs an `unsafe` block the crate forbids. So the
/// output goes through here: a closed pipe ends the output quietly and leaves
/// the exit code alone.
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once a write fails for a reason other than a closed pipe.
static WRITE_FAILED: AtomicBool = AtomicBool::new(false);

/// Whether some output was lost: a full disk under `-f json > out.json`, say.
/// The run then exits with the error code, as the gem would after raising.
pub(crate) fn write_failed() -> bool {
    WRITE_FAILED.load(Ordering::Relaxed)
}

pub(crate) fn write_out(args: std::fmt::Arguments) {
    write_to(&mut std::io::stdout().lock(), args, "stdout");
}

pub(crate) fn write_err(args: std::fmt::Arguments) {
    write_to(&mut std::io::stderr().lock(), args, "stderr");
}

fn write_to(w: &mut impl std::io::Write, args: std::fmt::Arguments, name: &str) {
    match w.write_fmt(args).and_then(|()| w.flush()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
        // A full disk, say. Say so once, on the other stream, carry on, and
        // let `run` turn it into the error exit code.
        Err(e) => {
            if !WRITE_FAILED.swap(true, Ordering::Relaxed) {
                let _ = std::io::Write::write_fmt(
                    &mut std::io::stderr(),
                    format_args!("reek-rs: cannot write to {name}: {e}\n"),
                );
            }
        }
    }
}

/// `print!`, `println!` and `eprintln!`, routed through `write_out` and
/// `write_err`. The CLI uses these and never the standard ones.
macro_rules! out {
    ($($arg:tt)*) => { $crate::cli::out::write_out(format_args!($($arg)*)) };
}

macro_rules! outln {
    ($($arg:tt)*) => {
        $crate::cli::out::write_out(format_args!("{}\n", format_args!($($arg)*)))
    };
}

macro_rules! errln {
    ($($arg:tt)*) => {
        $crate::cli::out::write_err(format_args!("{}\n", format_args!($($arg)*)))
    };
}

pub(crate) use {errln, out, outln};

/// Ruby's `warn`: the text and a newline, unless it already ends with one.
pub(crate) fn warn(text: &str) {
    if text.ends_with('\n') {
        write_err(format_args!("{text}"));
    } else {
        write_err(format_args!("{text}\n"));
    }
}
