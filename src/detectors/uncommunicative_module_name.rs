//! A module or class name that does not tell what it is: one letter, or a
//! number at the end.
//!
//! ref: lib/reek/smell_detectors/uncommunicative_module_name.rb

use super::prelude::*;
use super::uncommunicative_method_name::{ACCEPT_KEY, NamePatterns, REJECT_KEY, regexps};

/// ref: uncommunicative_module_name.rb#DEFAULT_REJECT_PATTERNS
const DEFAULT_REJECT_PATTERNS: &[&str] = &["^.$", "[0-9]$"];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UncommunicativeModuleName",
    contexts: &[Kind::Module, Kind::Class],
    extra_defaults,
    sniff,
};

/// ref: uncommunicative_module_name.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(REJECT_KEY, regexps(DEFAULT_REJECT_PATTERNS));
    m.insert(ACCEPT_KEY, Value::Array(Vec::new()));
    m
}

/// ref: uncommunicative_module_name.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let fully_qualified_name = s.full_name();
    let name = s.exp().name();
    let module_name = simple_name(&name);
    if acceptable_name(s, module_name, &fully_qualified_name) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has the name '{module_name}'"),
        vec![("name", json!(module_name))],
    )]
}

/// `accept` is matched against the full name, `reject` against the last
/// segment only.
///
/// ref: uncommunicative_module_name.rb#acceptable_name?
fn acceptable_name(s: &Sniff<'_, '_>, module_name: &str, fully_qualified_name: &str) -> bool {
    NamePatterns::of(s, ACCEPT_KEY).any_match(fully_qualified_name)
        || !NamePatterns::of(s, REJECT_KEY).any_match(module_name)
}

/// The last `::` segment of the name as written, so `class Alfa:: Bravo` is
/// `" Bravo"`. Ruby's `split` drops trailing empty segments.
///
/// ref: module.rb#simple_name (`name.split('::').last`)
fn simple_name(name: &str) -> &str {
    name.rsplit("::")
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;
    use crate::config::value::Pattern;

    fn re(source: &str) -> Value {
        Value::Regex(Pattern::new(source).unwrap())
    }

    fn names(found: &[SmellWarning]) -> Vec<String> {
        found
            .iter()
            .map(|w| w.parameter("name").unwrap().as_str().unwrap().to_string())
            .collect()
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let found = smells(&DETECTOR, "      class K\n      end\n");
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UncommunicativeModuleName");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "K");
        assert_eq!(w.message, "has the name 'K'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("K"))]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:23
    #[test]
    fn does_not_report_one_word_name() {
        for kind in ["class", "module"] {
            assert_eq!(smells(&DETECTOR, &format!("{kind} Alfa; end")), vec![]);
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:27
    #[test]
    fn reports_one_letter_name() {
        for kind in ["class", "module"] {
            assert_eq!(names(&smells(&DETECTOR, &format!("{kind} X; end"))), ["X"]);
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:31
    #[test]
    fn reports_name_of_the_form_x2() {
        for kind in ["class", "module"] {
            assert_eq!(
                names(&smells(&DETECTOR, &format!("{kind} X2; end"))),
                ["X2"]
            );
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:35
    #[test]
    fn reports_long_name_ending_in_a_number() {
        for kind in ["class", "module"] {
            let found = smells(&DETECTOR, &format!("{kind} Alfa2; end"));
            assert_eq!(names(&found), ["Alfa2"]);
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:44
    #[test]
    fn accept_patterns_make_smelly_names_pass() {
        for pattern in ["lfa1", "Alfa1"] {
            let found = smells_with(
                &DETECTOR,
                "class Alfa1; end",
                &opts(&[("accept", re(pattern))]),
            );
            assert_eq!(found, vec![], "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:55
    #[test]
    fn reject_patterns_reject_smelly_names() {
        for pattern in ["lfa", "Alf"] {
            let found = smells_with(
                &DETECTOR,
                "class Alfa; end",
                &opts(&[("reject", re(pattern))]),
            );
            assert_eq!(found.len(), 1, "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:64
    #[test]
    fn default_config_merges_in_the_default_accept_and_reject_patterns() {
        let expected: Map = opts(&[
            ("enabled", Value::Bool(true)),
            ("exclude", Value::Array(vec![])),
            ("reject", Value::Array(vec![re("^.$"), re("[0-9]$")])),
            ("accept", Value::Array(vec![])),
        ]);
        assert_eq!(DETECTOR.default_config(), expected);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_module_name_spec.rb:76
    #[test]
    fn contexts_are_classes_and_modules() {
        assert_eq!(DETECTOR.contexts, &[Kind::Module, Kind::Class]);
    }

    #[test]
    fn accept_sees_the_full_name_and_reject_the_last_segment() {
        let src = "module Alfa\n  class B; end\nend\nclass Charlie::D; end";
        let found = smells(&DETECTOR, src);
        let contexts: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(contexts, ["Alfa::B", "Charlie::D"]);
        assert_eq!(names(&found), ["B", "D"]);
        let found = smells_with(&DETECTOR, src, &opts(&[("accept", strs(&["^Alfa::"]))]));
        assert_eq!(names(&found), ["D"]);
    }

    /// The name is the constant's source on one line, `"Alfa::; C"` here, so
    /// its last segment is `"; C"`, which is not one character.
    #[test]
    fn a_name_split_over_lines_keeps_the_separator() {
        assert_eq!(smells(&DETECTOR, "class Alfa::\n  C; end"), vec![]);
        let found = smells(&DETECTOR, "module ::D; end");
        assert_eq!(found[0].context, "::D");
        assert_eq!(names(&found), ["D"]);
    }

    #[test]
    fn the_last_segment_is_the_name_as_written() {
        assert_eq!(simple_name("Alfa::Bravo"), "Bravo");
        assert_eq!(simple_name("::Bravo"), "Bravo");
        assert_eq!(simple_name("Alfa:: Bravo"), " Bravo");
        assert_eq!(simple_name("Alfa::"), "Alfa");
    }
}
