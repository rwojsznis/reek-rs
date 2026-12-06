//! The same call made more than `max_calls` times in one method.
//!
//! ref: lib/reek/smell_detectors/duplicate_method_call.rb

use super::prelude::*;
use regex::Regex;
use std::collections::HashMap;

const MAX_ALLOWED_CALLS_KEY: &str = "max_calls";
const DEFAULT_MAX_CALLS: i64 = 1;
const ALLOW_CALLS_KEY: &str = "allow_calls";

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "DuplicateMethodCall",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: duplicate_method_call.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_ALLOWED_CALLS_KEY, Value::Int(DEFAULT_MAX_CALLS));
    m.insert(ALLOW_CALLS_KEY, Value::Array(Vec::new()));
    m
}

/// ref: duplicate_method_call.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let max_allowed_calls = s.int_value(MAX_ALLOWED_CALLS_KEY);
    let allow_calls = s.array_value(ALLOW_CALLS_KEY);
    smelly_calls(s, max_allowed_calls, &allow_calls)
        .into_iter()
        .map(|found_call| {
            let occurs = found_call.occurs();
            s.smell_warning(
                found_call.lines,
                format!("calls '{}' {occurs} times", found_call.call),
                vec![("name", json!(found_call.call)), ("count", json!(occurs))],
            )
        })
        .collect()
}

/// One distinct call and the lines it occurs on.
///
/// ref: duplicate_method_call.rb FoundCall
struct FoundCall {
    /// `format_to_ruby` of the first occurrence: the gem's Hash keeps the
    /// first key it was given.
    call: String,
    lines: Vec<u32>,
}

impl FoundCall {
    fn occurs(&self) -> usize {
        self.lines.len()
    }
}

/// The calls of the context, grouped by structural equality in the order
/// each was first seen, then sorted by their text.
///
/// ref: duplicate_method_call.rb CallCollector#calls, #collect_calls
fn calls(s: &Sniff<'_, '_>) -> Vec<FoundCall> {
    let ctx = s.context();
    let sends = ctx
        .local_nodes(&[Kind::Send], &[Kind::Mlhs])
        .into_iter()
        .filter(|n| !(n.object_creation_call() || simple_method_call(n)));
    let blocks = ctx.local_nodes(&[Kind::Block], &[]);
    let mut index: HashMap<&Node, usize> = HashMap::new();
    let mut result: Vec<(&Node, Vec<u32>)> = Vec::new();
    for call_node in sends.chain(blocks) {
        match index.get(call_node) {
            Some(&i) => {
                if let Some((_, lines)) = result.get_mut(i) {
                    lines.push(call_node.line());
                }
            }
            None => {
                index.insert(call_node, result.len());
                result.push((call_node, vec![call_node.line()]));
            }
        }
    }
    let mut found: Vec<FoundCall> = result
        .into_iter()
        .map(|(node, lines)| FoundCall {
            call: node.format_to_ruby(),
            lines,
        })
        .collect();
    // Ruby's `sort_by` is not stable; two calls with the same text but a
    // different structure can only meet in one warning list, which the
    // examiner sorts anyway.
    found.sort_by(|a, b| a.call.cmp(&b.call));
    found
}

/// ref: CallCollector#smelly_calls, #smelly_call?
fn smelly_calls(
    s: &Sniff<'_, '_>,
    max_allowed_calls: i64,
    allow_calls: &[Value],
) -> Vec<FoundCall> {
    calls(s)
        .into_iter()
        .filter(|found_call| {
            i64::try_from(found_call.occurs()).unwrap_or(i64::MAX) > max_allowed_calls
                && !is_allowed_call(allow_calls, &found_call.call)
        })
        .collect()
}

/// A call without receiver and arguments: `foo`.
///
/// ref: CallCollector#simple_method_call?
fn simple_method_call(call_node: &Node) -> bool {
    call_node.receiver().is_none() && call_node.args().is_empty()
}

/// ref: CallCollector#allow_calls?
fn is_allowed_call(allow_calls: &[Value], method: &str) -> bool {
    allow_calls
        .iter()
        .any(|allow| interpolated_match(allow, method))
}

/// `/#{pattern}/ =~ text`: a String is the source of a regexp, a Regexp
/// keeps its own. A String the regex crate rejects matches nothing (the gem
/// raises `RegexpError`, which fails the whole source).
fn interpolated_match(pattern: &Value, text: &str) -> bool {
    match pattern {
        Value::Str(source) => Regex::new(source).is_ok_and(|r| r.is_match(text)),
        Value::Regex(p) => p.is_match(text),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;
    use crate::config::value::Pattern;

    fn names(found: &[SmellWarning]) -> Vec<String> {
        found
            .iter()
            .filter_map(|w| w.parameter("name").and_then(|v| v.as_str()))
            .map(str::to_string)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo(charlie)
          charlie.delta
          charlie.delta
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "DuplicateMethodCall");
        assert_eq!(w.lines, vec![4, 5]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.message, "calls 'charlie.delta' 2 times");
        assert_eq!(w.source, "string");
        assert_eq!(
            w.parameters,
            vec![
                ("name".to_string(), json!("charlie.delta")),
                ("count".to_string(), json!(2))
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:26
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo(charlie)
          charlie.delta
          charlie.delta
        end

        def echo(foxtrot)
          foxtrot.golf
          foxtrot.golf
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].lines, vec![4, 5]);
        assert_eq!(found[0].parameter("name"), Some(&json!("charlie.delta")));
        assert_eq!(found[0].parameter("count"), Some(&json!(2)));
        assert_eq!(found[1].lines, vec![9, 10]);
        assert_eq!(found[1].parameter("name"), Some(&json!("foxtrot.golf")));
        assert_eq!(found[1].parameter("count"), Some(&json!(2)));
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:47
    #[test]
    fn reports_repeated_call_to_lvar() {
        let src = "def alfa(bravo); bravo.charlie + bravo.charlie; end";
        assert_eq!(names(&smells(&DETECTOR, src)), ["bravo.charlie"]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:52
    #[test]
    fn reports_call_parameters() {
        let src = "def alfa; @bravo.charlie(2, 3) + @bravo.charlie(2, 3); end";
        assert_eq!(names(&smells(&DETECTOR, src)), ["@bravo.charlie(2, 3)"]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:57
    #[test]
    fn reports_nested_calls() {
        let src = "def alfa; @bravo.charlie.delta + @bravo.charlie.delta; end";
        assert_eq!(
            names(&smells(&DETECTOR, src)),
            ["@bravo.charlie", "@bravo.charlie.delta"]
        );
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:64
    #[test]
    fn ignores_calls_to_new() {
        let src = "def alfa; @bravo.new + @bravo.new; end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:71
    #[test]
    fn ignores_repeated_simple_method_calls() {
        let src = "
        def alfa
          bravo
          bravo
        end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:84
    #[test]
    fn reports_simple_calls_with_identical_blocks() {
        let src = "
        def alfa
          bravo { charlie }
          bravo { charlie }
        end
";
        assert_eq!(names(&smells(&DETECTOR, src)), ["bravo { charlie }"]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:95
    #[test]
    fn ignores_simple_calls_with_different_blocks() {
        let src = "
        def alfa
          bravo { charlie }
          bravo { delta }
        end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:108
    #[test]
    fn reports_calls_with_receivers_and_identical_blocks() {
        let src = "
        def alfa
          bravo.charlie { delta }
          bravo.charlie { delta }
        end
";
        // The examiner's order: by message, where ` ` sorts before `'`.
        assert_eq!(
            names(&smells(&DETECTOR, src)),
            ["bravo.charlie { delta }", "bravo.charlie"]
        );
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:119
    #[test]
    fn reports_calls_with_receivers_and_different_blocks() {
        let src = "
        def alfa
          bravo.charlie { delta }
          bravo.charlie { echo }
        end
";
        assert_eq!(names(&smells(&DETECTOR, src)), ["bravo.charlie"]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:132
    #[test]
    fn reports_repeated_attribute_assignment() {
        let src = "
        def alfa(bravo)
          @charlie[bravo] = true
          @charlie[bravo] = true
        end
";
        assert_eq!(names(&smells(&DETECTOR, src)), ["@charlie[bravo] = true"]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:143
    #[test]
    fn ignores_multi_assignments() {
        let src = "
        def alfa
          bravo, charlie = delta, echo
          charlie, bravo = delta, echo
        end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:156
    #[test]
    fn ignores_similar_calls() {
        let src = "def alfa(bravo) bravo.charlie == self.charlie end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:161
    #[test]
    fn respects_call_parameters() {
        let src = "def alfa; @bravo.charlie(3) + @bravo.charlie(2) end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    fn max_calls_3() -> Map {
        opts(&[(MAX_ALLOWED_CALLS_KEY, Value::Int(3))])
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:172
    #[test]
    fn max_calls_allows_double_calls() {
        let src = "def alfa(bravo); bravo.charlie + bravo.charlie; end";
        assert_eq!(smells_with(&DETECTOR, src, &max_calls_3()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:177
    #[test]
    fn max_calls_allows_triple_calls() {
        let src = "def alfa(bravo); bravo.charlie + bravo.charlie + bravo.charlie; end";
        assert_eq!(smells_with(&DETECTOR, src, &max_calls_3()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:182
    #[test]
    fn max_calls_reports_quadruple_calls() {
        let src = "
        def alfa
          bravo.charlie + bravo.charlie + bravo.charlie + bravo.charlie
        end
";
        let found = smells_with(&DETECTOR, src, &max_calls_3());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].parameter("count"), Some(&json!(4)));
        assert_eq!(found[0].lines, vec![3, 3, 3, 3]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:195
    #[test]
    fn allow_calls_ignores_the_methods_given() {
        let config = opts(&[(ALLOW_CALLS_KEY, strs(&["@bravo.charlie"]))]);
        let src = "def alfa; @bravo.charlie + @bravo.charlie; end";
        assert_eq!(smells_with(&DETECTOR, src, &config), vec![]);
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:201
    #[test]
    fn allow_calls_reports_other_methods() {
        let config = opts(&[(ALLOW_CALLS_KEY, strs(&["@delta.charlie"]))]);
        let src = "def alfa; @bravo.charlie + @bravo.charlie; end";
        assert_eq!(
            names(&smells_with(&DETECTOR, src, &config)),
            ["@bravo.charlie"]
        );
    }

    /// ref: spec/reek/smell_detectors/duplicate_method_call_spec.rb:207
    #[test]
    fn allow_calls_takes_regexps() {
        let pattern = Value::Regex(Pattern::new("charlie").unwrap());
        let config = opts(&[(ALLOW_CALLS_KEY, Value::Array(vec![pattern]))]);
        let src = "def alfa; puts @bravo.charlie; puts @bravo.charlie; end";
        assert_eq!(smells_with(&DETECTOR, src, &config), vec![]);
    }

    #[test]
    fn allow_calls_strings_are_regexps() {
        // `/#{allow}/`: the `.` matches any character, `^` anchors.
        let src = "def alfa; @bravo.charlie + @bravo.charlie; end";
        let config = opts(&[(ALLOW_CALLS_KEY, strs(&["^@bravo.c"]))]);
        assert_eq!(smells_with(&DETECTOR, src, &config), vec![]);
        let config = opts(&[(ALLOW_CALLS_KEY, strs(&["^bravo"]))]);
        assert_eq!(smells_with(&DETECTOR, src, &config).len(), 1);
        // A pattern the regex crate rejects allows nothing.
        let config = opts(&[(ALLOW_CALLS_KEY, strs(&["charlie("]))]);
        assert_eq!(smells_with(&DETECTOR, src, &config).len(), 1);
    }

    #[test]
    fn the_first_occurrence_names_the_call() {
        // `foo.bar()` and `foo.bar` are the same node; the gem's Hash keeps
        // the first key, so the first spelling is the one reported.
        let src = "def alfa(foo); foo.bar(); foo.bar; end";
        let found = smells(&DETECTOR, src);
        assert_eq!(found[0].message, "calls 'foo.bar()' 2 times");
    }

    /// The gem keeps a string literal's bytes, so `"\xE7"` and `"\xA9"` are
    /// different nodes. The shared AST scrubs invalid UTF-8 to U+FFFD in
    /// `ast::lower` (`lossy`), which makes them equal.
    #[test]
    fn strings_with_different_invalid_bytes_are_different_calls() {
        let src = "def alfa\n  \"\\xE7\".to_xs\n  \"\\xA9\".to_xs\nend\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    #[test]
    fn csend_and_numblock_are_not_collected() {
        // Only `send` and `block` nodes are collected, as in the gem.
        let src = "def alfa(a); a&.b; a&.b; a.c { _1 }; a.c { _1 }; end";
        assert_eq!(names(&smells(&DETECTOR, src)), ["a.c"]);
    }

    #[test]
    fn looks_inside_blocks_and_singleton_classes() {
        let src = "
        def alfa
          class << self; a.b; end
          x { a.c }
          a.c
          a.b
        end
";
        assert_eq!(names(&smells(&DETECTOR, src)), ["a.b", "a.c"]);
    }
}
