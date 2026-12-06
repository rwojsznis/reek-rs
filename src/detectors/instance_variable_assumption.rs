//! A class whose methods read instance variables that `initialize` does not
//! set.
//!
//! ref: lib/reek/smell_detectors/instance_variable_assumption.rb

use super::prelude::*;
use std::collections::HashSet;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "InstanceVariableAssumption",
    contexts: &[Kind::Class],
    extra_defaults: defaults,
    sniff,
};

/// One warning per variable, in the order the variables are first read.
///
/// ref: instance_variable_assumption.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let method_expressions = s.context().node_instance_methods();
    let initialized: HashSet<String> = variables_from_initializers(&method_expressions)
        .into_iter()
        .collect();
    // `(variables_from_context - variables_from_initializers).uniq`
    let mut seen = HashSet::new();
    let assumptions: Vec<String> = variables_from_context(&method_expressions)
        .into_iter()
        .filter(|variable| !initialized.contains(variable) && seen.insert(variable.clone()))
        .collect();
    assumptions
        .iter()
        .map(|assumption| build_smell_warning(s, assumption))
        .collect()
}

/// ref: instance_variable_assumption.rb#build_smell_warning
fn build_smell_warning(s: &Sniff<'_, '_>, assumption: &str) -> SmellWarning {
    s.smell_warning(
        vec![s.source_line()],
        format!("assumes too much for instance variable '{assumption}'"),
        vec![("assumption", json!(assumption))],
    )
}

/// The instance variables any `initialize` assigns, nested code included.
///
/// ref: instance_variable_assumption.rb#variables_from_initializers
fn variables_from_initializers(methods: &[&Node]) -> Vec<String> {
    variables_from_initialize(methods)
        .flat_map(|method| method.each_node(&[Kind::Ivasgn], &[]))
        .map(|node| node.name().into_owned())
        .collect()
}

/// ref: instance_variable_assumption.rb#variables_from_initialize
fn variables_from_initialize<'a>(methods: &[&'a Node]) -> impl Iterator<Item = &'a Node> {
    methods
        .iter()
        .copied()
        .filter(|method| method.name() == "initialize")
}

/// The instance variables the methods read, except inside `@x ||= ...`.
///
/// ref: instance_variable_assumption.rb#variables_from_context
fn variables_from_context(methods: &[&Node]) -> Vec<String> {
    methods
        .iter()
        .flat_map(|method| method.each_node(&[Kind::Ivar], &[Kind::OrAsgn]))
        .map(|node| node.name().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn assumptions(src: &str) -> Vec<(String, String)> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| {
                let a = w
                    .parameter("assumption")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                (w.context, a)
            })
            .collect()
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:8
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              def bravo
                @charlie
              end
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "InstanceVariableAssumption");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(
            w.message,
            "assumes too much for instance variable '@charlie'"
        );
        assert_eq!(w.source, "string");
        assert_eq!(
            w.parameters,
            vec![("assumption".to_string(), json!("@charlie"))]
        );
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:25
    #[test]
    fn does_count_all_occurrences() {
        let src = "\
            class Alfa
              def bravo
                @charlie
              end

              def delta
                @echo
              end
            end

        ";
        let found = smells(&DETECTOR, src);
        let got: Vec<(&[u32], Option<&serde_json::Value>)> = found
            .iter()
            .map(|w| (w.lines.as_slice(), w.parameter("assumption")))
            .collect();
        assert_eq!(
            got,
            [
                (&[1][..], Some(&json!("@charlie"))),
                (&[1][..], Some(&json!("@echo")))
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:44
    #[test]
    fn does_not_report_an_empty_class() {
        let src = "\
            class Alfa
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:53
    #[test]
    fn does_not_report_when_lazy_initializing() {
        let src = "\
            class Alfa
              def bravo
                @charlie ||= 1
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:65
    #[test]
    fn reports_variable_even_if_others_are_initialized() {
        let src = "\
            class Alfa
              def initialize
                @bravo = 1
              end

              def charlie
                [@bravo, @delta]
              end
            end
        ";
        assert_eq!(
            assumptions(src),
            [("Alfa".to_string(), "@delta".to_string())]
        );
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:81
    #[test]
    fn reports_inner_class_even_if_outer_class_initializes_the_variable() {
        let src = "\
            class Alfa
              def initialize
                @bravo = 1
              end

              class Charlie
                def delta
                  @bravo
                end
              end
            end
        ";
        assert_eq!(
            assumptions(src),
            [("Alfa::Charlie".to_string(), "@bravo".to_string())]
        );
    }

    /// ref: spec/reek/smell_detectors/instance_variable_assumption_spec.rb:99
    #[test]
    fn does_not_report_when_the_initialize_is_in_a_nested_struct_class() {
        let src = "\
            class Foo
              Bar = Struct.new(:status) do
                def initialize(status)
                  super
                  p 'bar created'
                end
              end

              def initialize
                @foo = :foo
              end

              def foo?
                @foo == :foo
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// The order is that of the first read, each variable once.
    #[test]
    fn reports_each_variable_once_in_order_of_first_read() {
        let src = "class Alfa\n  def b\n    @z + @a + @z\n  end\n  def initialize\n    @q = @y\n  end\nend\n";
        let found = smells(&DETECTOR, src);
        let params: Vec<&serde_json::Value> = found
            .iter()
            .filter_map(|w| w.parameter("assumption"))
            .collect();
        // `smells` sorts by message, so compare as a set here.
        assert_eq!(params.len(), 3);
        for v in ["@a", "@y", "@z"] {
            assert!(params.contains(&&json!(v)), "{v}");
        }
    }
}
