//! A block inside a block, nested deeper than `max_allowed_nesting`.
//!
//! ref: lib/reek/smell_detectors/nested_iterators.rb

use super::prelude::*;
use regex::Regex;

const MAX_ALLOWED_NESTING_KEY: &str = "max_allowed_nesting";
const DEFAULT_MAX_ALLOWED_NESTING: i64 = 1;
const IGNORE_ITERATORS_KEY: &str = "ignore_iterators";
const DEFAULT_IGNORE_ITERATORS: &[&str] = &["tap", "Tempfile.create"];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "NestedIterators",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: nested_iterators.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(
        MAX_ALLOWED_NESTING_KEY,
        Value::Int(DEFAULT_MAX_ALLOWED_NESTING),
    );
    m.insert(
        IGNORE_ITERATORS_KEY,
        Value::Array(
            DEFAULT_IGNORE_ITERATORS
                .iter()
                .map(|s| Value::Str((*s).to_string()))
                .collect(),
        ),
    );
    m
}

/// A block and how deep it is nested.
///
/// ref: nested_iterators.rb Iterator (renamed: `Iterator` is a std trait)
struct Iter<'a> {
    exp: &'a Node,
    depth: i64,
}

/// One warning per depth deeper than allowed, with the lines of every
/// independent deepest iterator at that depth.
///
/// ref: nested_iterators.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let scout = Scout {
        ignore_iterators: s
            .array_value(IGNORE_ITERATORS_KEY)
            .iter()
            .map(Matcher::new)
            .collect(),
    };
    let max_allowed_nesting = s.int_value(MAX_ALLOWED_NESTING_KEY);
    // ref: #find_violations, #find_candidates
    let violations = scout
        .scout(Some(s.exp()), 0)
        .into_iter()
        .filter(|it| it.depth > max_allowed_nesting);
    // `group_by(&:depth)`: groups in the order each depth first occurs.
    let mut groups: Vec<(i64, Vec<u32>)> = Vec::new();
    for it in violations {
        match groups.iter_mut().find(|(depth, _)| *depth == it.depth) {
            Some((_, lines)) => lines.push(it.exp.line()),
            None => groups.push((it.depth, vec![it.exp.line()])),
        }
    }
    groups
        .into_iter()
        .map(|(depth, lines)| {
            s.smell_warning(
                lines,
                format!("contains iterators nested {depth} deep"),
                vec![("depth", json!(depth))],
            )
        })
        .collect()
}

/// An `ignore_iterators` entry, compiled once per context.
enum Matcher {
    Regex(Regex),
    Never,
}

impl Matcher {
    /// `/#{pattern}/`: a String is the source of a regexp, a Regexp keeps
    /// its own. A String the regex crate rejects matches nothing (the gem
    /// raises `RegexpError`, which fails the whole source).
    fn new(pattern: &Value) -> Matcher {
        match pattern {
            Value::Str(source) => Regex::new(source).map_or(Matcher::Never, Matcher::Regex),
            Value::Regex(p) => Matcher::Regex(p.regex().clone()),
            _ => Matcher::Never,
        }
    }

    fn is_match(&self, text: &str) -> bool {
        match self {
            Matcher::Regex(r) => r.is_match(text),
            Matcher::Never => false,
        }
    }
}

struct Scout {
    ignore_iterators: Vec<Matcher>,
}

impl Scout {
    /// The independent most deeply nested iterators in `exp`.
    ///
    /// ref: nested_iterators.rb#scout
    fn scout<'a>(&self, exp: Option<&'a Node>, depth: i64) -> Vec<Iter<'a>> {
        let Some(exp) = exp else {
            return Vec::new();
        };
        exp.each_node(&[Kind::Block], &[Kind::Block])
            .into_iter()
            .flat_map(|iterator| {
                let new_depth = self.increment_depth(iterator, depth);
                // The block's body is one level deeper; the call it hangs
                // off (`a.each { }.map { }`) is at the same level.
                let mut nested_iterators = self.scout(iterator.block_body(), new_depth);
                nested_iterators.extend(self.scout(iterator.call(), depth));
                if nested_iterators.is_empty() {
                    vec![Iter {
                        exp: iterator,
                        depth: new_depth,
                    }]
                } else {
                    nested_iterators
                }
            })
            .collect()
    }

    /// ref: nested_iterators.rb#increment_depth
    fn increment_depth(&self, iterator: &Node, depth: i64) -> i64 {
        if self.ignored_iterator(iterator) {
            depth
        } else {
            depth + 1
        }
    }

    /// ref: nested_iterators.rb#ignored_iterator?
    fn ignored_iterator(&self, exp: &Node) -> bool {
        let call = exp.call().map_or_default(Node::format_to_ruby);
        self.ignore_iterators.iter().any(|m| m.is_match(&call)) || exp.without_block_arguments()
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;

    fn depths(found: &[SmellWarning]) -> Vec<i64> {
        found
            .iter()
            .filter_map(|w| w.parameter("depth").and_then(serde_json::Value::as_i64))
            .collect()
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(bravo)
        bravo.each do |charlie|
          charlie.each { |delta| delta }
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "NestedIterators");
        assert_eq!(w.lines, vec![4]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "contains iterators nested 2 deep");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("depth".to_string(), json!(2))]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:24
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      def alfa
        bravo.each do |charlie|
          charlie.each { |delta| delta }
        end

        echo.each do |foxtrot|
          foxtrot.each do |golf|
            golf.each { |hotel| hotel }
          end
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].lines, vec![4]);
        assert_eq!(found[0].parameter("depth"), Some(&json!(2)));
        assert_eq!(found[1].lines, vec![9]);
        assert_eq!(found[1].parameter("depth"), Some(&json!(3)));
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:44
    #[test]
    fn reports_no_smells_with_no_iterators() {
        assert_eq!(smells(&DETECTOR, "def alfa; end"), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:49
    #[test]
    fn reports_no_smells_with_one_iterator() {
        let src = "
      def alfa(bravo)
        bravo.each { |charlie| charlie }
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:59
    #[test]
    fn ignores_object_tap() {
        let src = "
      def alfa(bravo)
        bravo.tap do |charlie|
          charlie.each { |delta| delta }
        end
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:71
    #[test]
    fn ignores_tempfile_create() {
        let src = "
      def alfa(bravo)
        Tempfile.create('bravo', '.') do |charlie|
          charlie.each { |delta| delta }
        end
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:83
    #[test]
    fn ignores_successive_iterators() {
        let src = "
      def alfa
        @bravo.each   { |charlie| charlie }
        @charlie.each { |delta| delta }
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:94
    #[test]
    fn ignores_chained_iterators() {
        let src = "
      def alfa
        bravo.sort_by { |charlie| charlie }.each { |delta| delta }
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:104
    #[test]
    fn detects_an_iterator_with_an_empty_block() {
        let src = "
      def alfa
        bravo do |charlie|
          charlie { |delta| }
        end
      end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:116
    #[test]
    fn reports_nesting_inside_iterator_arguments() {
        let src = "
      def alfa(bravo)
        bravo(
          charlie.each do |delta|
            delta.each { |echo| echo }
          end
        )
      end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:130
    #[test]
    fn reports_the_deepest_level_of_nesting_only() {
        let src = "
      def alfa(bravo)
        bravo.each do |charlie|
          charlie.each do |delta|
            delta.each { |echo| echo }
          end
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(depths(&found), [3]);
        assert_eq!(found[0].lines, vec![5]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:146
    #[test]
    fn reports_all_lines_on_which_nested_iterators_occur() {
        let src = "
      def alfa
        @bravo.each { |charlie| charlie.each { |delta| @echo.send } }
        @foxtrot.each { |golf| golf.each { |hotel| @india.send } }
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![3, 4]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:157
    #[test]
    fn handles_super_with_a_block() {
        let src = "
      def alfa
        super do |bravo|
          bravo.each { |charlie| charlie }
        end
      end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:169
    #[test]
    fn handles_super_with_a_block_and_arguments() {
        let src = "
      def alfa
        super(delta) do |bravo|
          bravo.each { |charlie| charlie }
        end
      end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:181
    #[test]
    fn ignores_iterators_without_block_arguments() {
        let src = "
      def alfa
        bravo do
          charlie.each { |delta| delta }
        end
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:194
    #[test]
    fn ignores_lambdas_that_are_not_nested() {
        let src = "
        def alfa
          bravo ->(charlie) { delta }
        end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:204
    #[test]
    fn reports_nested_lambdas() {
        let src = "
        def alfa
          bravo ->(charlie) do
            delta ->(echo) { echo }
          end
        end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:217
    #[test]
    fn reports_nested_iterators_called_via_safe_navigation() {
        let src = "
      def alfa(bravo)
        bravo&.each do |charlie|
          charlie&.each { |delta| delta }
        end
      end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:229
    #[test]
    fn ignores_unnested_iterators_called_via_safe_navigation() {
        let src = "
      def alfa(bravo)
        bravo&.each { |charlie| charlie }
        delta&.each { |echo| echo }
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    fn max_nesting_3() -> Map {
        opts(&[(MAX_ALLOWED_NESTING_KEY, Value::Int(3))])
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:245
    #[test]
    fn max_nesting_allows_3_levels() {
        let src = "
        def alfa(bravo)
          bravo.each do |charlie|
            charlie.each do |delta|
              delta.each { |echo| echo }
            end
          end
        end
";
        assert_eq!(smells_with(&DETECTOR, src, &max_nesting_3()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:259
    #[test]
    fn max_nesting_reports_4_levels() {
        let src = "
        def alfa(bravo)
          bravo.each do |charlie|
            charlie.each do |delta|
              delta.each do |echo|
                echo.each { |foxtrot| foxtrot }
              end
            end
          end
        end
";
        assert_eq!(depths(&smells_with(&DETECTOR, src, &max_nesting_3())), [4]);
    }

    fn ignore_me() -> Map {
        opts(&[(IGNORE_ITERATORS_KEY, strs(&["ignore_me"]))])
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:281
    #[test]
    fn ignores_the_ignored_iterator_nested_inside_another() {
        let src = "
        def alfa(bravo)
          bravo.each do |charlie|
            charlie.ignore_me { |delta| delta }
          end
        end
";
        assert_eq!(smells_with(&DETECTOR, src, &ignore_me()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:293
    #[test]
    fn ignores_an_iterator_nested_inside_the_ignored_iterator() {
        let src = "
        def alfa(bravo)
          bravo.ignore_me do |charlie|
            charlie.each { |delta| delta }
          end
        end
";
        assert_eq!(smells_with(&DETECTOR, src, &ignore_me()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:305
    #[test]
    fn reports_nested_iterators_inside_the_ignored_iterator() {
        let src = "
        def alfa(bravo)
          bravo.ignore_me do |charlie|
            charlie.each do |delta|
              delta.each { |echo| echo }
            end
          end
        end
";
        assert_eq!(depths(&smells_with(&DETECTOR, src, &ignore_me())), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:319
    #[test]
    fn reports_nested_iterators_outside_the_ignored_iterator() {
        let src = "
        def alfa(bravo)
          bravo.each do |charlie|
            charlie.each do |delta|
              delta.ignore_me { |echo| echo }
            end
          end
        end
";
        assert_eq!(depths(&smells_with(&DETECTOR, src, &ignore_me())), [2]);
    }

    /// ref: spec/reek/smell_detectors/nested_iterators_spec.rb:333
    #[test]
    fn reports_nested_iterators_with_the_ignored_iterator_between_them() {
        let src = "
        def alfa(bravo)
          bravo.each do |charlie|
            charlie.ignore_me do |delta|
              delta.each { |echo| echo }
            end
          end
        end
";
        assert_eq!(depths(&smells_with(&DETECTOR, src, &ignore_me())), [2]);
    }

    #[test]
    fn numbered_parameter_blocks_are_not_iterators() {
        // A `numblock` is not a `block`: it neither counts nor stops the
        // search.
        let src = "
        def alfa(bravo)
          bravo.each { _1.each { |c| c.each { |d| d } } }
        end
";
        assert_eq!(depths(&smells(&DETECTOR, src)), [2]);
    }

    #[test]
    fn ignore_iterators_are_regexps_on_the_call_text() {
        // `Tempfile.create`'s `.` matches any character.
        let src = "
        def alfa(bravo)
          TempfileXcreate do |charlie|
            charlie.each { |delta| delta }
          end
        end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
