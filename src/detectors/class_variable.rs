//! A class or module that declares or uses class variables.
//!
//! ref: lib/reek/smell_detectors/class_variable.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "ClassVariable",
    contexts: &[Kind::Class, Kind::Module],
    extra_defaults: defaults,
    sniff,
};

/// The node types the gem looks for. Its list also has `:cvdecl`, which is
/// not a parser node type, so it never matches and is left out.
const CLASS_VARIABLE_KINDS: &[Kind] = &[Kind::Cvar, Kind::Cvasgn];

/// ref: class_variable.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    class_variables_in_context(s)
        .into_iter()
        .map(|(variable, occurrences)| {
            let lines = occurrences.iter().map(|n| n.line()).collect();
            s.smell_warning(
                lines,
                format!("declares the class variable '{variable}'"),
                vec![("name", json!(variable))],
            )
        })
        .collect()
}

/// The class variables declared or used in the module, grouped by name in
/// the order the names first appear (Ruby's `group_by`).
///
/// ref: class_variable.rb#class_variables_in_context
fn class_variables_in_context<'a>(s: &Sniff<'_, 'a>) -> Vec<(String, Vec<&'a Node>)> {
    let mut groups: Vec<(String, Vec<&'a Node>)> = Vec::new();
    for node in s.context().local_nodes(CLASS_VARIABLE_KINDS, &[]) {
        let name = node.name();
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, nodes)) => nodes.push(node),
            None => groups.push((name.into_owned(), vec![node])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn names(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .iter()
            .filter_map(|w| w.parameter("name").and_then(|v| v.as_str()))
            .map(str::to_string)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              @@bravo = 5
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "ClassVariable");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "declares the class variable '@@bravo'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("@@bravo"))]);
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:22
    #[test]
    fn does_count_all_class_variables() {
        let src = "\
            class Alfa
              @@bravo = 42
              @@charlie = 99
            end
        ";
        assert_eq!(names(src), ["@@bravo", "@@charlie"]);
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:35
    #[test]
    fn does_not_report_class_instance_variables() {
        let src = "\
            class Alfa
              @bravo = 42
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:46, :56
    #[test]
    fn records_nothing_without_class_variables() {
        for scope in ["class", "module"] {
            let src = format!("{scope} Alfa\n  def bravo; end\nend\n");
            assert_eq!(smells(&DETECTOR, &src), vec![], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:69
    #[test]
    fn reports_a_class_variable_set_in_a_method() {
        for scope in ["class", "module"] {
            let src = format!("{scope} Alfa\n  def bravo\n    @@charlie = {{}}\n  end\nend\n");
            assert_eq!(names(&src), ["@@charlie"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:81
    #[test]
    fn reports_a_class_variable_used_in_a_method() {
        for scope in ["class", "module"] {
            let src = format!("{scope} Alfa\n  def bravo\n    puts @@charlie\n  end\nend\n");
            assert_eq!(names(&src), ["@@charlie"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/class_variable_spec.rb:93
    #[test]
    fn reports_a_class_variable_set_in_the_body_and_used_in_a_method() {
        for scope in ["class", "module"] {
            let src = format!(
                "{scope} Alfa\n  @@bravo = 42\n\n  def charlie\n    puts @@bravo\n  end\nend\n"
            );
            let found = smells(&DETECTOR, &src);
            assert_eq!(found.len(), 1, "{scope}");
            assert_eq!(found[0].lines, vec![2, 5], "{scope}");
        }
    }

    /// Every occurrence is a line, in source order, nested modules excluded.
    #[test]
    fn reports_every_occurrence_but_not_in_nested_modules() {
        let src = "class Alfa\n  @@b ||= 1\n  class << self\n    def c; @@b += @@b; end\n  end\n  \
                   module Inner\n    @@b = 2\n  end\nend\n";
        let found = smells(&DETECTOR, src);
        let got: Vec<(&str, &[u32])> = found
            .iter()
            .map(|w| (w.context.as_str(), w.lines.as_slice()))
            .collect();
        assert_eq!(got, [("Alfa", &[2, 4, 4][..]), ("Alfa::Inner", &[7][..])]);
    }
}
