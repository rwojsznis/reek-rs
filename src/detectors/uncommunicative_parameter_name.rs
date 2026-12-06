//! A parameter name that does not tell what the parameter is: one letter, a
//! number at the end, a capital letter, or a leading underscore on a
//! parameter the method uses.
//!
//! ref: lib/reek/smell_detectors/uncommunicative_parameter_name.rb

use super::prelude::*;
use super::uncommunicative_method_name::{
    ACCEPT_KEY, NamePatterns, REJECT_KEY, acceptable_name, regexps,
};
use crate::context::Context;

/// ref: uncommunicative_parameter_name.rb#DEFAULT_REJECT_PATTERNS
const DEFAULT_REJECT_PATTERNS: &[&str] = &["^.$", "[0-9]$", "[A-Z]", "^_"];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UncommunicativeParameterName",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: uncommunicative_parameter_name.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(REJECT_KEY, regexps(DEFAULT_REJECT_PATTERNS));
    m.insert(ACCEPT_KEY, Value::Array(Vec::new()));
    m
}

/// ref: uncommunicative_parameter_name.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let accept = NamePatterns::of(s, ACCEPT_KEY);
    let reject = NamePatterns::of(s, REJECT_KEY);
    let context = s.context();
    s.exp()
        .parameters()
        .into_iter()
        .filter(|param| uncommunicative_parameter(context, &accept, &reject, param))
        .map(|param| {
            let name = param.name();
            s.smell_warning(
                vec![s.source_line()],
                format!("has the parameter name '{name}'"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

/// A used parameter is reported even when its name says it is unused.
///
/// ref: uncommunicative_parameter_name.rb#uncommunicative_parameter?
fn uncommunicative_parameter(
    context: &Context<'_>,
    accept: &NamePatterns,
    reject: &NamePatterns,
    parameter: &Node,
) -> bool {
    // `plain_name` is `name.to_s`: an anonymous `*`, `**` or `&` is "".
    !acceptable_name(accept, reject, &parameter.name())
        && (context.uses_param(parameter) || !parameter.marked_unused())
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;
    use crate::config::value::Pattern;

    fn re(source: &str) -> Value {
        Value::Regex(Pattern::new(source).unwrap())
    }

    fn names(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .iter()
            .map(|w| w.parameter("name").unwrap().as_str().unwrap().to_string())
            .collect()
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(x)
        x
      end
";
        let found = smells(&DETECTOR, src.strip_prefix('\n').unwrap());
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UncommunicativeParameterName");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "has the parameter name 'x'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("x"))]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:22
    #[test]
    fn does_count_all_occurrences() {
        let src = "def alfa(x, y)\n  [x, y]\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|w| w.lines == vec![1]));
        assert_eq!(names(src), ["x", "y"]);
    }

    /// The examples run once with a receiver and once without.
    ///
    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:34
    fn for_each_host(check: impl Fn(&str)) {
        for host in ["alfa.", ""] {
            check(host);
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:37
    #[test]
    fn does_not_report_two_letter_parameter_names() {
        for_each_host(|host| {
            let src = format!("def {host}bravo(ab); charlie(ab); end");
            assert_eq!(names(&src), Vec::<String>::new());
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:42
    #[test]
    fn reports_names_of_the_form_x2() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(x2) charlie(x2) end")),
                ["x2"]
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:47
    #[test]
    fn reports_long_name_ending_in_a_number() {
        for_each_host(|host| {
            let src = format!("def {host}bravo(param2) charlie(param2) end");
            assert_eq!(names(&src), ["param2"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:52
    #[test]
    fn reports_unused_parameters() {
        for_each_host(|host| {
            assert_eq!(names(&format!("def {host}bravo(x); charlie; end")), ["x"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:57
    #[test]
    fn reports_splat_parameters() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(*a); charlie(a); end")),
                ["a"]
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:62
    #[test]
    fn reports_double_splat_parameters() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(**a); charlie(a); end")),
                ["a"]
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:67
    #[test]
    fn reports_block_parameters() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(&a); charlie(a); end")),
                ["a"]
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:72
    #[test]
    fn does_not_report_unused_anonymous_parameter() {
        for_each_host(|host| {
            let src = format!("def {host}bravo(_); charlie; end");
            assert_eq!(names(&src), Vec::<String>::new());
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:77
    #[test]
    fn reports_used_anonymous_parameter() {
        for_each_host(|host| {
            assert_eq!(names(&format!("def {host}bravo(_); charlie(_) end")), ["_"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:82
    #[test]
    fn reports_used_parameters_marked_as_unused() {
        for_each_host(|host| {
            let src = format!("def {host}bravo(_unused) charlie(_unused) end");
            assert_eq!(names(&src), ["_unused"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:87
    #[test]
    fn does_not_report_anonymous_splat() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(*); end")),
                Vec::<String>::new()
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:91
    #[test]
    fn does_not_report_anonymous_double_splat() {
        for_each_host(|host| {
            assert_eq!(
                names(&format!("def {host}bravo(**); end")),
                Vec::<String>::new()
            );
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:95
    #[test]
    fn reports_names_inside_array_decomposition() {
        for_each_host(|host| {
            let src = format!("def {host}bravo((x, charlie)) delta(x, charlie) end");
            assert_eq!(names(&src), ["x"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:101
    #[test]
    fn reports_names_inside_nested_array_decomposition() {
        for_each_host(|host| {
            let src = format!("def {host}bravo((charlie, (delta, x))) echo(charlie, x) end");
            assert_eq!(names(&src), ["x"]);
        });
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:112
    #[test]
    fn accept_patterns_make_smelly_names_pass() {
        let src = "def alfa(bar2); charlie(bar2); end";
        assert_eq!(smells(&DETECTOR, src).len(), 1);
        for pattern in ["bar2", "ar2"] {
            let found = smells_with(&DETECTOR, src, &opts(&[("accept", re(pattern))]));
            assert_eq!(found, vec![], "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:123
    #[test]
    fn reject_patterns_reject_smelly_names() {
        let src = "def alfa(bravo); charlie(bravo); end";
        for pattern in ["brav", "ravo"] {
            let found = smells_with(&DETECTOR, src, &opts(&[("reject", re(pattern))]));
            assert_eq!(found.len(), 1, "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:132
    #[test]
    fn default_config_merges_in_the_default_accept_and_reject_patterns() {
        let expected: Map = opts(&[
            ("enabled", Value::Bool(true)),
            ("exclude", Value::Array(vec![])),
            (
                "reject",
                Value::Array(vec![re("^.$"), re("[0-9]$"), re("[A-Z]"), re("^_")]),
            ),
            ("accept", Value::Array(vec![])),
        ]);
        assert_eq!(DETECTOR.default_config(), expected);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_parameter_name_spec.rb:145
    #[test]
    fn contexts_are_method_definitions() {
        assert_eq!(DETECTOR.contexts, &[Kind::Def, Kind::Defs]);
    }

    #[test]
    fn reports_keyword_and_optional_parameters_in_order() {
        let src = "def alfa(a = 1, *b, c:, d: 2, **e, &f); end";
        assert_eq!(names(src), ["a", "b", "c", "d", "e", "f"]);
    }

    #[test]
    fn does_not_report_forwarded_arguments() {
        assert_eq!(
            names("def alfa(...); bravo(...); end"),
            Vec::<String>::new()
        );
        assert_eq!(names("def alfa(&); bravo(&); end"), Vec::<String>::new());
    }
}
