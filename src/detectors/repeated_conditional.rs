//! The same condition tested more than `max_ifs` times in one class.
//!
//! ref: lib/reek/smell_detectors/repeated_conditional.rb

use super::prelude::*;
use std::collections::HashMap;

const MAX_IDENTICAL_IFS_KEY: &str = "max_ifs";
const DEFAULT_MAX_IFS: i64 = 2;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "RepeatedConditional",
    contexts: &[Kind::Class],
    extra_defaults,
    sniff,
};

/// ref: repeated_conditional.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_IDENTICAL_IFS_KEY, Value::Int(DEFAULT_MAX_IFS));
    m
}

/// ref: repeated_conditional.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let max_identical_ifs = s.int_value(MAX_IDENTICAL_IFS_KEY);
    conditional_counts(s)
        .into_iter()
        .filter(|(_, lines)| i64::try_from(lines.len()).unwrap_or(i64::MAX) > max_identical_ifs)
        .map(|(key, lines)| {
            let occurs = lines.len();
            let expression = key.format_to_ruby();
            s.smell_warning(
                lines,
                format!("tests '{expression}' at least {occurs} times"),
                vec![("name", json!(expression)), ("count", json!(occurs))],
            )
        })
        .collect()
}

/// `block_given?`, which every method taking a block tests.
///
/// ref: repeated_conditional.rb#BLOCK_GIVEN_CONDITION
fn is_block_given_condition(node: &Node) -> bool {
    node.is(Kind::Send)
        && matches!(
            node.children.as_slice(),
            [Child::Nil, Child::Sym(name)] if name == "block_given?"
        )
}

/// The conditions of the class's `if`s, then of its `case`s, each with the
/// lines it is tested on. Keyed by structural equality in first-seen order,
/// as the gem's Hash is; the key is the first node seen, so its text names
/// the condition.
///
/// ref: repeated_conditional.rb#conditional_counts
fn conditional_counts<'a>(s: &Sniff<'_, 'a>) -> Vec<(&'a Node, Vec<u32>)> {
    let ctx = s.context();
    let mut index: HashMap<&'a Node, usize> = HashMap::new();
    let mut result: Vec<(&'a Node, Vec<u32>)> = Vec::new();
    for stmt in [Kind::If, Kind::Case] {
        for node in ctx.local_nodes(&[stmt], &[]) {
            let Some(condition) = node.condition() else {
                continue;
            };
            if is_block_given_condition(condition) {
                continue;
            }
            match index.get(condition) {
                Some(&i) => {
                    if let Some((_, lines)) = result.get_mut(i) {
                        lines.push(condition.line());
                    }
                }
                None => {
                    index.insert(condition, result.len());
                    result.push((condition, vec![condition.line()]));
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/repeated_conditional_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        attr_accessor :bravo

        def charlie
          puts \"Repeat 1!\" if bravo
        end

        def delta
          puts \"Repeat 2!\" if bravo
        end

        def echo
          puts \"Repeat 3!\" if bravo
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "RepeatedConditional");
        assert_eq!(w.lines, vec![6, 10, 14]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "tests 'bravo' at least 3 times");
        assert_eq!(w.source, "string");
        assert_eq!(
            w.parameters,
            vec![
                ("name".to_string(), json!("bravo")),
                ("count".to_string(), json!(3))
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/repeated_conditional_spec.rb:35
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        attr_accessor :bravo

        def charlie
          puts \"Repeat 1!\" if bravo
          puts \"And again!\" if bravo
        end

        def delta
          puts \"Repeat 2!\" if bravo
        end

        def echo
          puts \"Repeat 3!\" if bravo
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![6, 7, 11, 15]);
        assert_eq!(found[0].parameter("count"), Some(&json!(4)));
    }

    /// ref: spec/reek/smell_detectors/repeated_conditional_spec.rb:60
    #[test]
    fn does_not_report_two_repeated_conditionals() {
        let src = "
      class Alfa
        attr_accessor :bravo

        def charlie
          puts \"Repeat 1!\" if bravo
        end

        def delta
          puts \"Repeat 2!\" if bravo
        end
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/repeated_conditional_spec.rb:78
    #[test]
    fn counts_if_and_case_alike() {
        let src = "
      class Alfa
        attr_accessor :bravo

        def charlie
          puts \"Repeat 1!\" if bravo
        end

        def delta
          case bravo
          when 1 then puts \"Repeat 2!\"
          else 'nothing'
          end
        end

        def echo
          puts \"Repeat 3!\" if bravo
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        // Every `if` before every `case`.
        assert_eq!(found[0].lines, vec![6, 17, 10]);
    }

    #[test]
    fn ignores_block_given_and_nested_classes() {
        let src = "
      class Alfa
        def a; 1 if block_given?; 2 if block_given?(); 3 if block_given?; end
        def b; x if c; end
        class Bravo
          def b; x if c; x if c; x if c; end
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].context, "Alfa::Bravo");
        assert_eq!(found[0].lines, vec![6, 6, 6]);
    }

    #[test]
    fn names_the_condition_by_its_first_spelling() {
        let src = "
      class Alfa
        def a; 1 if c(); 2 if c; 3 unless c; end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found[0].message, "tests 'c()' at least 3 times");
    }

    #[test]
    fn honours_max_ifs() {
        let src = "class Alfa; def a; 1 if b; 2 if b; end; end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
        let found = smells_with(&DETECTOR, src, &opts(&[("max_ifs", Value::Int(1))]));
        assert_eq!(found.len(), 1);
    }
}
