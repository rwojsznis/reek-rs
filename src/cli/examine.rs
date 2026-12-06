//! The sources to examine, and examining them in parallel.
//!
//! Design decision 4: sources are examined on the rayon pool, and each result
//! is handed on in the order the source locator found the files, as soon as
//! it and every one before it is done. So the progress marks and the error
//! messages come out in the gem's order, at any thread count.

use rayon::prelude::*;
use reek_rs::errors::ReekError;
use reek_rs::smell_warning::SmellWarning;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;

/// One source: a file the locator found, or standard input.
///
/// ref: lib/reek/source/source_code.rb
#[derive(Debug)]
pub(crate) struct Source {
    /// The name the reports print: the path as found, `STDIN`, or
    /// `--stdin-filename`. ref: source_code.rb#origin
    pub(crate) origin: String,
    input: Input,
}

#[derive(Debug)]
enum Input {
    File(PathBuf),
    Bytes(Vec<u8>),
}

impl Source {
    pub(crate) fn file(path: PathBuf) -> Source {
        Source {
            origin: path.to_string_lossy().into_owned(),
            input: Input::File(path),
        }
    }

    /// Standard input, already read.
    pub(crate) fn piped(origin: String, bytes: Vec<u8>) -> Source {
        Source {
            origin,
            input: Input::Bytes(bytes),
        }
    }

    /// The source text, which must be UTF-8. ref: source_code.rb#code
    ///
    /// # Errors
    ///
    /// The file cannot be read (the gem's `wrap_exceptions` makes that an
    /// `IncomprehensibleSourceError`), or it is not UTF-8.
    pub(crate) fn read(&self) -> Result<String, ReekError> {
        let bytes = match &self.input {
            Input::File(path) => std::fs::read(path).map_err(|e| {
                ReekError::incomprehensible(&self.origin, &reek_rs::errors::io_message(&e))
            })?,
            Input::Bytes(bytes) => bytes.clone(),
        };
        String::from_utf8(bytes)
            .map_err(|_| ReekError::encoding(&self.origin, "invalid byte sequence in UTF-8"))
    }
}

/// A source's smells, or why it could not be examined.
pub(crate) type Outcome = Result<Vec<SmellWarning>, ReekError>;

/// Examines every source in parallel. `each` sees each outcome in source
/// order; the outcomes come back in source order too.
pub(crate) fn examine_all<E, F>(sources: &[Source], examine: E, mut each: F) -> Vec<Outcome>
where
    E: Fn(&Source) -> Outcome + Sync,
    F: FnMut(&Source, &Outcome),
{
    let (tx, rx) = mpsc::channel();
    let work = |tx: mpsc::Sender<(usize, Outcome)>| {
        sources
            .par_iter()
            .enumerate()
            .for_each_with(tx, |tx, (i, source)| {
                // The receiver only goes away if the main thread has
                // stopped, and then nobody wants the result.
                let _ = tx.send((i, examine(source)));
            });
    };
    std::thread::scope(|scope| {
        // With a single source rayon runs the work on this thread rather than
        // on the pool, so it needs the pool's stack size too.
        let spawned = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, {
                let tx = tx.clone();
                move || work(tx)
            });
        if spawned.is_err() {
            // No thread to stream from: do the work here, then drain.
            work(tx.clone());
        }
        drop(tx);
        let mut waiting = BTreeMap::new();
        let mut outcomes = Vec::with_capacity(sources.len());
        for (i, outcome) in rx {
            waiting.insert(i, outcome);
            while let Some(outcome) = waiting.remove(&outcomes.len()) {
                each(&sources[outcomes.len()], &outcome);
                outcomes.push(outcome);
            }
        }
        outcomes
    })
}

/// The stack every examining thread gets.
///
/// The lowering, the comment associator and the context builder recurse once
/// per nesting level, and Prism accepts about 10,000 levels before it calls
/// the source too deep. 8 MiB runs out near 8,000 in a release build; 64 MiB
/// covers Prism's limit. Only the pages a deep source touches are used.
const STACK_SIZE: usize = 64 * 1024 * 1024;

/// Sizes the global pool. `RAYON_NUM_THREADS` still sets the thread count.
///
/// A worker thread's default stack (2 MiB) fails on a deeply nested file; see
/// `STACK_SIZE`.
pub(crate) fn install_pool() {
    // Fails only if a pool is already installed, which is then used as is.
    let _ = rayon::ThreadPoolBuilder::new()
        .stack_size(STACK_SIZE)
        .build_global();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_outcomes_on_in_source_order() {
        let sources: Vec<Source> = (0..200)
            .map(|i| Source::piped(format!("s{i}"), Vec::new()))
            .collect();
        let mut seen = Vec::new();
        let outcomes = examine_all(
            &sources,
            |s| {
                // Later sources finish first.
                let n: u64 = s.origin[1..].parse().unwrap();
                std::thread::sleep(std::time::Duration::from_micros(200 - n));
                if n.is_multiple_of(7) {
                    Err(ReekError::new(s.origin.clone()))
                } else {
                    Ok(Vec::new())
                }
            },
            |s, _| seen.push(s.origin.clone()),
        );
        let expected: Vec<String> = (0..200).map(|i| format!("s{i}")).collect();
        assert_eq!(seen, expected);
        assert_eq!(outcomes.len(), 200);
        assert!(outcomes[7].is_err() && outcomes[8].is_ok());
    }

    #[test]
    fn reads_utf8_and_rejects_the_rest() {
        assert_eq!(
            Source::piped("STDIN".into(), b"def x; end".to_vec())
                .read()
                .unwrap(),
            "def x; end"
        );
        let err = Source::piped("STDIN".into(), vec![b'"', 0xFF, b'"'])
            .read()
            .unwrap_err();
        assert!(err.message.contains("encoding error"), "{err:?}");
        let missing = Source::file(PathBuf::from("/nonexistent/reek-rs/x.rb"))
            .read()
            .unwrap_err();
        assert!(
            missing.message.contains("/nonexistent/reek-rs/x.rb"),
            "{missing:?}"
        );
    }
}
