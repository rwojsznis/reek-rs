//! A bang method (`save!`) without a method of the same name minus the bang.
//!
//! ref: lib/reek/smell_detectors/missing_safe_method.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "MissingSafeMethod",
    contexts: &[Kind::Class],
    extra_defaults: defaults,
    sniff,
};

/// ref: missing_safe_method.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let methods = s.context().node_instance_methods();
    let ignore_method_names = s.array_value(super::EXCLUDE_KEY);
    methods
        .iter()
        .filter(|m| missing_safe_method(m, &methods, &ignore_method_names))
        .map(|method_sexp| {
            let name = method_sexp.name();
            s.smell_warning(
                vec![method_sexp.line()],
                format!("has missing safe method '{name}'"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

/// ref: missing_safe_method.rb#missing_safe_method?
fn missing_safe_method(
    method_sexp: &Node,
    methods: &[&Node],
    ignore_method_names: &[Value],
) -> bool {
    if !method_sexp.ends_with_bang() {
        return false;
    }
    if ignore_method(method_sexp, ignore_method_names) {
        return false;
    }
    !version_without_bang_exists(method_sexp, methods)
}

/// ref: missing_safe_method.rb#version_without_bang_exists?
fn version_without_bang_exists(method_sexp: &Node, methods: &[&Node]) -> bool {
    let without_bang = method_sexp.name_without_bang();
    methods
        .iter()
        .any(|sexp_item| sexp_item.name() == without_bang)
}

/// The `exclude` list read as method names: `include?` compares with `==`,
/// so only an equal String excludes a method, never a Regexp.
///
/// ref: missing_safe_method.rb#ignore_method?
fn ignore_method(method_node: &Node, ignore_method_names: &[Value]) -> bool {
    let name = method_node.name();
    ignore_method_names
        .iter()
        .any(|v| matches!(v, Value::Str(s) if *s == name))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;

    fn names(src: &str) -> Vec<(String, Vec<u32>)> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| {
                let name = w.parameter("name").unwrap().as_str().unwrap().to_string();
                (name, w.lines)
            })
            .collect()
    }

    /// ref: spec/reek/smell_detectors/missing_safe_method_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo!
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "MissingSafeMethod");
        assert_eq!(w.lines, vec![3]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has missing safe method 'bravo!'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("bravo!"))]);
    }

    /// ref: spec/reek/smell_detectors/missing_safe_method_spec.rb:23
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo!
        end

        def charlie!
        end
      end
";
        assert_eq!(
            names(src),
            [
                ("bravo!".to_string(), vec![3]),
                ("charlie!".to_string(), vec![6])
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/missing_safe_method_spec.rb:39
    #[test]
    fn reports_nothing_when_method_and_bang_counterpart_exist() {
        let src = "
      class Alfa
        def bravo
        end

        def bravo!
        end
      end
";
        assert_eq!(names(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/missing_safe_method_spec.rb:53
    #[test]
    fn does_not_report_methods_we_excluded_via_comment() {
        let src = "
      # :reek:MissingSafeMethod { exclude: [ bravo! ] }
      class Alfa
        def bravo!
        end

        def charlie!
        end
      end
";
        assert_eq!(names(src), [("charlie!".to_string(), vec![7])]);
    }

    /// `exclude` names methods exactly; a pattern only excludes contexts.
    #[test]
    fn exclude_matches_method_names_exactly() {
        let src = "class Alfa\n  def bravo!; end\n  def charlie!; end\nend\n";
        let found = smells_with(&DETECTOR, src, &opts(&[("exclude", strs(&["bravo"]))]));
        assert_eq!(found.len(), 2);
        let found = smells_with(&DETECTOR, src, &opts(&[("exclude", strs(&["charlie!"]))]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].parameter("name"), Some(&json!("bravo!")));
    }

    /// Methods in nested `def`s and in `class << self` count; nested classes
    /// are theirs.
    #[test]
    fn looks_through_everything_but_nested_modules() {
        let src = "
class Alfa
  class << self
    def bravo!; end
  end
  def charlie
    def charlie!; end
  end
  class Delta
    def echo!; end
  end
end
";
        let found = smells(&DETECTOR, src);
        let got: Vec<(&str, &str)> = found
            .iter()
            .map(|w| (w.context.as_str(), w.message.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Alfa", "has missing safe method 'bravo!'"),
                ("Alfa::Delta", "has missing safe method 'echo!'"),
            ]
        );
    }
}
