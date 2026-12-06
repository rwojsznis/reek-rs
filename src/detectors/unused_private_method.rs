//! A private instance method the class never calls.
//!
//! ref: lib/reek/smell_detectors/unused_private_method.rb

use super::prelude::*;
use std::collections::HashSet;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UnusedPrivateMethod",
    contexts: &[Kind::Class],
    extra_defaults,
    sniff,
};

/// Disabled unless the configuration enables it.
///
/// ref: unused_private_method.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(super::ENABLED_KEY, Value::Bool(false));
    m
}

/// An unused private method: its name and line.
///
/// ref: unused_private_method.rb#Hit
#[derive(Debug)]
struct Hit {
    name: String,
    line: u32,
}

/// ref: unused_private_method.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    hits(s)
        .into_iter()
        .map(|hit| {
            let name = hit.name;
            s.smell_warning(
                vec![hit.line],
                format!("has the unused private instance method '{name}'"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

/// ref: unused_private_method.rb#hits
fn hits(s: &Sniff<'_, '_>) -> Vec<Hit> {
    unused_private_methods(s)
        .into_iter()
        .filter(|&m| !ignore_method(s, m))
        .map(|m| {
            let context = s.tree.get(m);
            Hit {
                name: context.name(),
                line: context.exp.line(),
            }
        })
        .collect()
}

/// ref: unused_private_method.rb#unused_private_methods
fn unused_private_methods(s: &Sniff<'_, '_>) -> Vec<CtxId> {
    let tree = s.tree;
    let defined_private_methods = tree.defined_instance_methods(s.ctx, Some(Visibility::Private));
    let mut called_method_names: HashSet<String> = tree
        .instance_method_calls(s.ctx)
        .into_iter()
        .map(|c| tree.get(c).name())
        .collect();
    called_method_names.extend(tree.instance_method_names_via_to_call(s.ctx));
    defined_private_methods
        .into_iter()
        .filter(|&m| !called_method_names.contains(&tree.get(m).name()))
        .collect()
}

/// Whether an `exclude` entry matches `Parent#method`: a String as a
/// substring, a Regexp as a pattern (Ruby's `full_name[ignore_context]`).
///
/// ref: unused_private_method.rb#ignore_method?
fn ignore_method(s: &Sniff<'_, '_>, method: CtxId) -> bool {
    let ignore_contexts = s.array_value(super::EXCLUDE_KEY);
    let context = s.tree.get(method);
    let parent = context.parent.map_or_default(|p| s.tree.full_name(p));
    let full_name = format!("{parent}#{}", context.name());
    ignore_contexts.iter().any(|c| c.matches(&full_name))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells_with};
    use super::*;
    use crate::config::value::Pattern;

    /// The gem's `reek_of` matcher enables the detector.
    fn smells(src: &str) -> Vec<SmellWarning> {
        smells_with(&DETECTOR, src, &opts(&[("enabled", Value::Bool(true))]))
    }

    fn found(src: &str) -> Vec<(String, String, Vec<u32>)> {
        smells(src)
            .into_iter()
            .map(|w| {
                let name = w.parameter("name").unwrap().as_str().unwrap().to_string();
                (w.context, name, w.lines)
            })
            .collect()
    }

    fn hit(context: &str, name: &str, line: u32) -> (String, String, Vec<u32>) {
        (context.to_string(), name.to_string(), vec![line])
    }

    #[test]
    fn is_disabled_by_default() {
        assert_eq!(
            DETECTOR.default_config().get("enabled"),
            Some(&Value::Bool(false))
        );
        let src = "class Alfa\n  private\n  def charlie; end\nend\n";
        assert_eq!(super::super::test_support::smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        private

        def charlie
        end
      end
";
        let found = smells(src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UnusedPrivateMethod");
        assert_eq!(w.lines, vec![5]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(
            w.message,
            "has the unused private instance method 'charlie'"
        );
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("charlie"))]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:25
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        private

        def charlie
        end

        def charlie
        end
      end
";
        assert_eq!(
            found(src),
            [hit("Alfa", "charlie", 5), hit("Alfa", "charlie", 8)]
        );
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:44, :95
    #[test]
    fn reports_instance_methods() {
        let src = "
        class Alfa
          private
          def bravo; end
          def charlie; end
        end
";
        assert_eq!(
            found(src),
            [hit("Alfa", "bravo", 4), hit("Alfa", "charlie", 5)]
        );
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:58
    #[test]
    fn reports_instance_methods_in_the_correct_class() {
        let src = "
        class Alfa
          class Bravo
            private
            def charlie; end
          end
        end
";
        assert_eq!(found(src), [hit("Alfa::Bravo", "charlie", 5)]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:73
    #[test]
    fn discounts_calls_to_identically_named_methods_in_nested_classes() {
        let src = "
        class Alfa
          class Bravo
            def bravo
              charlie
            end

            private
            def charlie; end
          end

          private
          def charlie; end
        end
";
        assert_eq!(found(src), [hit("Alfa", "charlie", 13)]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:109
    #[test]
    fn reports_instance_methods_defined_as_private_with_a_modifier() {
        let src = "
        class Alfa
          private def bravo; end
        end
";
        assert_eq!(found(src), [hit("Alfa", "bravo", 3)]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:122
    #[test]
    fn does_not_report_methods_excluded_via_comment() {
        let src = "
        # :reek:UnusedPrivateMethod { exclude: [ bravo ] }
        class Alfa
          private
          def bravo; end
          def charlie; end
        end
";
        assert_eq!(found(src), [hit("Alfa", "charlie", 6)]);
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:139, :156,
    /// :169, :181
    #[test]
    fn reports_nothing_for_used_protected_or_public_methods() {
        for src in [
            // :139 only used private methods
            "class Alfa\n  def bravo\n    charlie\n  end\n\n  private\n  def charlie; end\nend\n",
            // :156 unused protected methods
            "class Alfa\n  protected\n  def bravo; end\nend\n",
            // :169 unused public methods
            "class Alfa\n  def bravo; end\nend\n",
            // :181 used via `Method#to_call`
            "class Alfa\n  def bravo\n    arr.each(&method(:charlie))\n  end\n\n  private\n\n  def charlie; end\nend\n",
        ] {
            assert_eq!(found(src), vec![], "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/unused_private_method_spec.rb:209, :217
    #[test]
    fn excludes_methods_via_the_app_configuration() {
        let src = "
        class Alfa
          private
          def bravo; end
          def charlie; end
        end
";
        for exclude in [
            Value::Str("Alfa#charlie".into()),
            Value::Regex(Pattern::new("charlie").unwrap()),
        ] {
            let found = smells_with(
                &DETECTOR,
                src,
                &opts(&[
                    ("enabled", Value::Bool(true)),
                    ("exclude", Value::Array(vec![exclude])),
                ]),
            );
            let names: Vec<_> = found.iter().map(|w| w.parameter("name").unwrap()).collect();
            assert_eq!(names, [&json!("bravo")]);
        }
    }

    /// Private attribute writers count as private methods, by the
    /// attribute's name.
    #[test]
    fn private_attribute_writers() {
        let src = "class Alfa\n  private\n  attr_writer :bravo\n  def charlie; self.bravo = 1; end\nend\n";
        assert_eq!(
            found(src),
            [hit("Alfa", "bravo", 3), hit("Alfa", "charlie", 4)]
        );
    }
}
