//! Examining one source: parse, build contexts, run the detectors.
//!
//! ref: lib/reek/examiner.rb

use crate::config::value::{Map, Value};
use crate::context;
use crate::detectors::{self, Detector};
use crate::errors::ReekError;
use crate::smell_warning::SmellWarning;
use crate::source;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The smells in `text`, sorted and de-duplicated.
///
/// `directive` maps detector names to their `.reek.yml` options;
/// `detectors` is the `--smell` selection.
///
/// ref: examiner.rb#smells, #run, #examine_tree
///
/// # Errors
///
/// A syntax error, a malformed `:reek:` comment, or a detector that failed;
/// the gem's `wrap_exceptions` turns the last into an
/// `IncomprehensibleSourceError`, and so does this.
pub fn examine(
    text: &str,
    origin: &str,
    directive: &Map,
    detectors: &[&Detector],
) -> Result<Vec<SmellWarning>, ReekError> {
    let ast = source::parse(text, origin)?;
    let run = catch_unwind(AssertUnwindSafe(|| {
        let tree = context::build(&ast.root);
        let mut out = Vec::new();
        for id in tree.each() {
            let Some(kind) = tree.get(id).type_() else {
                continue;
            };
            for detector in detectors.iter().filter(|d| d.contexts.contains(&kind)) {
                let options = directive.get(detector.smell_type).and_then(Value::as_map);
                out.extend(detectors::run(detector, options, &tree, id)?);
            }
        }
        Ok(out)
    }));
    let mut smells = match run {
        Ok(result) => result?,
        Err(panic) => {
            let detail = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("a detector panicked");
            return Err(ReekError::incomprehensible(origin, detail));
        }
    };
    smells.sort();
    smells.dedup();
    Ok(smells)
}
