//! Running one detector over a snippet, for the detectors' unit tests.
//!
//! The gem's specs use `expect(src).to reek_of(:Smell, ...)`; these helpers
//! give the warnings themselves, so a test can assert any field.

use super::{Detector, run};
use crate::config::value::{Map, Value};
use crate::context;
use crate::smell_warning::SmellWarning;

/// The warnings `detector` finds in `src` with its default options.
pub(crate) fn smells(detector: &Detector, src: &str) -> Vec<SmellWarning> {
    smells_with(detector, src, &Map::new())
}

/// The warnings `detector` finds in `src` with `options` as its `.reek.yml`
/// directive.
pub(crate) fn smells_with(detector: &Detector, src: &str, options: &Map) -> Vec<SmellWarning> {
    let ast = crate::source::parse(src, "string").unwrap();
    let tree = context::build(&ast.root);
    let mut out: Vec<SmellWarning> = tree
        .each()
        .into_iter()
        .filter(|&id| {
            tree.get(id)
                .type_()
                .is_some_and(|t| detector.contexts.contains(&t))
        })
        .flat_map(|id| run(detector, Some(options), &tree, id).unwrap())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A directive from `(key, value)` pairs.
pub(crate) fn opts(pairs: &[(&str, Value)]) -> Map {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.clone()))
        .collect()
}

/// A list of strings, as a list option.
#[allow(dead_code)] // for the detectors' tests
pub(crate) fn strs(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| Value::Str((*s).to_string())).collect())
}
