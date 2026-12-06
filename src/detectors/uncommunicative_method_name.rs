//! A method name that does not tell what the method does: one letter, a
//! number at the end, or a capital letter (camelCase).
//!
//! ref: lib/reek/smell_detectors/uncommunicative_method_name.rb
//!
//! This module also holds what the four Uncommunicative* detectors share:
//! how an `accept` or `reject` pattern matches a name.

use super::prelude::*;
use crate::config::value::Pattern;
use regex::Regex;
use std::cell::RefCell;
use std::collections::HashMap;

/// ref: uncommunicative_method_name.rb#REJECT_KEY
pub(super) const REJECT_KEY: &str = "reject";
/// ref: uncommunicative_method_name.rb#ACCEPT_KEY
pub(super) const ACCEPT_KEY: &str = "accept";
/// ref: uncommunicative_method_name.rb#DEFAULT_REJECT_PATTERNS
const DEFAULT_REJECT_PATTERNS: &[&str] = &["^[a-z]$", "[0-9]$", "[A-Z]"];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UncommunicativeMethodName",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: uncommunicative_method_name.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(REJECT_KEY, regexps(DEFAULT_REJECT_PATTERNS));
    m.insert(ACCEPT_KEY, Value::Array(Vec::new()));
    m
}

/// ref: uncommunicative_method_name.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let name = s.context().name();
    if acceptable_name(
        &NamePatterns::of(s, ACCEPT_KEY),
        &NamePatterns::of(s, REJECT_KEY),
        &name,
    ) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has the name '{name}'"),
        vec![("name", json!(name))],
    )]
}

/// A list of default Regexps. The sources are the gem's: they use nothing the
/// `regex` crate reads differently from Onigmo, and a name has no newline, so
/// `^` and `$` (line anchors in Ruby) mean the start and the end of the name.
pub(super) fn regexps(sources: &[&str]) -> Value {
    Value::Array(
        sources
            .iter()
            .filter_map(|source| Pattern::new(source).ok().map(Value::Regex))
            .collect(),
    )
}

/// ref: uncommunicative_method_name.rb#acceptable_name?,
/// uncommunicative_parameter_name.rb#acceptable_name?,
/// uncommunicative_variable_name.rb#acceptable_name?
pub(super) fn acceptable_name(accept: &NamePatterns, reject: &NamePatterns, name: &str) -> bool {
    accept.any_match(name) || !reject.any_match(name)
}

/// The patterns of an `accept` or `reject` option, as `name.match(pattern)`
/// reads each one.
///
/// A Regexp is searched for in the name. A String is not a substring here, as
/// it is for `exclude`: `String#match` compiles it with `Regexp.new`, so
/// `accept: ['^x$']` accepts `x` only. A String that does not compile, and a
/// value that is neither a String nor a Regexp, match nothing (the gem raises,
/// and the source is reported as incomprehensible).
#[derive(Debug)]
pub(super) struct NamePatterns(Vec<Regex>);

impl NamePatterns {
    /// The option `key` for the context, as `Array(value(key, context))`.
    pub(super) fn of(s: &Sniff<'_, '_>, key: &str) -> NamePatterns {
        NamePatterns(
            s.array_value(key)
                .iter()
                .filter_map(|v| match v {
                    Value::Regex(p) => Some(p.regex().clone()),
                    Value::Str(source) => compile(source),
                    _ => None,
                })
                .collect(),
        )
    }

    pub(super) fn any_match(&self, name: &str) -> bool {
        self.0.iter().any(|r| r.is_match(name))
    }
}

thread_local! {
    /// String patterns compiled so far: every context asks for the same few.
    static COMPILED: RefCell<HashMap<String, Option<Regex>>> = RefCell::new(HashMap::new());
}

/// `Regexp.new(source)`, compiled by the `regex` crate (accepted diffs 2
/// and 21).
fn compile(source: &str) -> Option<Regex> {
    COMPILED.with(|compiled| {
        compiled
            .borrow_mut()
            .entry(source.to_string())
            .or_insert_with(|| Regex::new(source).ok())
            .clone()
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;

    fn re(source: &str) -> Value {
        Value::Regex(Pattern::new(source).unwrap())
    }

    fn found(src: &str) -> bool {
        !smells(&DETECTOR, src).is_empty()
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let found = smells(&DETECTOR, "      def m; end\n");
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UncommunicativeMethodName");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "m");
        assert_eq!(w.message, "has the name 'm'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("m"))]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:21
    #[test]
    fn reports_one_word_names() {
        assert!(found("def a; end"));
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:26
    #[test]
    fn reports_names_ending_with_a_digit() {
        assert!(found("def xyz1; end"));
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:31
    #[test]
    fn reports_camelcased_names() {
        assert!(found("def aBBa; end"));
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:36
    #[test]
    fn does_not_report_one_letter_special_characters() {
        for symbol in ["+", "-", "/", "*"] {
            assert!(!found(&format!("def {symbol}; end")), "{symbol}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:46
    #[test]
    fn accept_patterns_make_smelly_names_pass() {
        let found = smells_with(&DETECTOR, "def x; end", &opts(&[("accept", re("x"))]));
        assert_eq!(found, vec![]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:55
    #[test]
    fn reject_patterns_reject_smelly_names() {
        for pattern in ["alf", "lfa"] {
            let found = smells_with(
                &DETECTOR,
                "def alfa; end",
                &opts(&[("reject", re(pattern))]),
            );
            assert_eq!(found.len(), 1, "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:64
    #[test]
    fn default_config_merges_in_the_default_accept_and_reject_patterns() {
        let expected: Map = opts(&[
            ("enabled", Value::Bool(true)),
            ("exclude", Value::Array(vec![])),
            (
                "reject",
                Value::Array(vec![re("^[a-z]$"), re("[0-9]$"), re("[A-Z]")]),
            ),
            ("accept", Value::Array(vec![])),
        ]);
        assert_eq!(DETECTOR.default_config(), expected);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_method_name_spec.rb:76
    #[test]
    fn contexts_are_instance_and_singleton_methods() {
        assert_eq!(DETECTOR.contexts, &[Kind::Def, Kind::Defs]);
    }

    #[test]
    fn reports_singleton_methods_by_their_name() {
        let found = smells(&DETECTOR, "class Alfa; def self.x; end; end");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].context, "Alfa#self.x");
        assert_eq!(found[0].message, "has the name 'x'");
    }

    /// `String#match` reads a String as a regexp, not as a substring.
    #[test]
    fn string_patterns_are_regexps() {
        let src = "def x; end\ndef xa; end\ndef y; end";
        let found = smells_with(&DETECTOR, src, &opts(&[("accept", strs(&["^x$"]))]));
        let names: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(names, ["y"]);
        let found = smells_with(&DETECTOR, src, &opts(&[("reject", strs(&["x."]))]));
        let names: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(names, ["xa"]);
    }

    #[test]
    fn a_string_pattern_that_does_not_compile_matches_nothing() {
        let found = smells_with(&DETECTOR, "def x; end", &opts(&[("accept", strs(&["("]))]));
        assert_eq!(found.len(), 1);
    }
}
