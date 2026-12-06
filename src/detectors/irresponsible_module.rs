//! A class or module without a comment that says what it is for.
//!
//! ref: lib/reek/smell_detectors/irresponsible_module.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "IrresponsibleModule",
    contexts: &[Kind::Casgn, Kind::Class, Kind::Module],
    extra_defaults: defaults,
    sniff,
};

/// ref: irresponsible_module.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    if descriptive_context(s) || s.context().namespace_module() {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        "has no descriptive comment",
        Vec::new(),
    )]
}

/// ref: irresponsible_module.rb#descriptive_context?
fn descriptive_context(s: &Sniff<'_, '_>) -> bool {
    s.context().descriptively_commented()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    /// No warnings, as a list `contexts` can be compared with.
    const NONE: [&str; 0] = [];

    const SCOPES: [&str; 2] = ["class", "module"];

    fn contexts(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| w.context)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "IrresponsibleModule");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has no descriptive comment");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:20
    #[test]
    fn does_count_all_occurrences() {
        let src = "\
            class Alfa
              # Method is necessary because we don't count namespace classes.
              def bravo; end
              class Charlie
              end
            end
        ";
        let found: Vec<(String, Vec<u32>)> = smells(&DETECTOR, src)
            .into_iter()
            .map(|w| (w.context, w.lines))
            .collect();
        assert_eq!(
            found,
            [
                ("Alfa".to_string(), vec![1]),
                ("Alfa::Charlie".to_string(), vec![4])
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:36
    #[test]
    fn reports_a_scope_without_a_comment() {
        for scope in SCOPES {
            let src = format!("{scope} Alfa\nend\n");
            assert_eq!(contexts(&src), ["Alfa"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:45
    #[test]
    fn does_not_report_a_scope_having_a_comment() {
        for scope in SCOPES {
            let src = format!("# Do not report me, I'm responsible!\n{scope} Alfa; end\n");
            assert_eq!(contexts(&src), NONE, "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:54
    #[test]
    fn reports_a_scope_with_an_empty_comment() {
        for scope in SCOPES {
            let src = format!("#\n#\n#\n{scope} Alfa; end\n");
            assert_eq!(contexts(&src), ["Alfa"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:65
    #[test]
    fn reports_a_scope_with_a_preceding_comment_with_intermittent_material() {
        for scope in SCOPES {
            let src = format!(
                "# This is a comment that should not be related to Bravo\n\n\
                 require 'alfa'\n\n{scope} Bravo\nend\n"
            );
            assert_eq!(contexts(&src), ["Bravo"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:78
    #[test]
    fn reports_a_scope_with_only_a_trailing_comment() {
        for scope in SCOPES {
            let src = format!("{scope} Alfa\nend # This belongs to Alfa but doesn't count\n");
            assert_eq!(contexts(&src), ["Alfa"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:87
    #[test]
    fn does_not_report_a_scope_used_only_as_a_namespace() {
        for scope in SCOPES {
            let src = format!(
                "{scope} Alfa\n  # Describes Bravo\n  {scope} Bravo\n    def charlie\n    end\n  end\nend\n"
            );
            assert!(!contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:101
    #[test]
    fn does_not_report_a_scope_used_only_as_a_namespace_for_several_nested_modules() {
        for scope in SCOPES {
            let src = format!(
                "{scope} Alfa\n  # Describes Bravo\n  class Bravo\n    def charlie\n    end\n  end\n\n  \
                 # Describes Delta\n  module Delta\n  end\nend\n"
            );
            assert!(!contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:119
    #[test]
    fn reports_a_namespace_scope_that_also_has_methods() {
        for scope in SCOPES {
            let src = format!(
                "{scope} Alfa\n  def bravo\n  end\n\n  # Describes Charlie\n  {scope} Charlie\n  end\nend\n"
            );
            assert!(contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:134
    #[test]
    fn reports_a_namespace_scope_that_also_has_singleton_methods() {
        for scope in SCOPES {
            let src = format!(
                "{scope} Alfa\n  def self.bravo\n  end\n\n  # Describes Charlie\n  {scope} Charlie\n  end\nend\n"
            );
            assert!(contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:149
    #[test]
    fn does_not_report_a_namespace_scope_with_a_class_defined_through_assignment() {
        for scope in SCOPES {
            let src = format!(
                "{scope} Alfa\n  # Bravo is responsible\n  Bravo = Class.new Charlie do\n    def delta; end\n  end\nend\n"
            );
            assert!(!contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:162
    #[test]
    fn does_not_report_a_scope_only_containing_constants() {
        for scope in SCOPES {
            let src = format!("{scope} Alfa\n  Bravo = 23\nend\n");
            assert!(!contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:172
    #[test]
    fn reports_a_scope_that_contains_method_calls() {
        for scope in SCOPES {
            let src = format!("{scope} Alfa\n  bravo :charlie\nend\n");
            assert!(contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:182
    #[test]
    fn reports_a_scope_that_contains_non_constant_assignments() {
        for scope in SCOPES {
            let src = format!("{scope} Alfa\n  bravo = charlie\nend\n");
            assert!(contexts(&src).contains(&"Alfa".to_string()), "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:192
    #[test]
    fn reports_an_irresponsible_class_defined_through_assignment() {
        for scope in SCOPES {
            let src = format!(
                "# Alfa is responsible, but Bravo is not\n{scope} Alfa\n  \
                 Bravo = Class.new Charlie # Only \"class\" is supposed to reek here.\nend\n"
            );
            assert_eq!(contexts(&src), ["Alfa::Bravo"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:203
    #[test]
    fn reports_structs_defined_through_assignment() {
        for scope in SCOPES {
            let src = format!(
                "# Alfa is responsible, but Bravo is not\n{scope} Alfa\n  Bravo = Struct.new(:charlie)\nend\n"
            );
            assert_eq!(contexts(&src), ["Alfa::Bravo"], "{scope}");
        }
    }

    /// ref: spec/reek/smell_detectors/irresponsible_module_spec.rb:214
    #[test]
    fn does_not_report_constants_that_are_not_classes() {
        for scope in SCOPES {
            let src = format!(
                "# Alfa is responsible\n{scope} Alfa\n  Bravo = 23\n  Charlie = Hash.new\n  \
                 Delta = ''.freeze\n  Echo = Class.new.new\nend\n"
            );
            assert_eq!(contexts(&src), NONE, "{scope}");
        }
    }

    #[test]
    fn reports_data_defined_through_assignment() {
        let src = "# Alfa is responsible\nmodule Alfa\n  Bravo = Data.define(:charlie)\nend\n";
        assert_eq!(contexts(src), ["Alfa::Bravo"]);
        // Alfa only holds a constant, so it is a namespace.
        let src =
            "module Alfa\n  # Bravo is a value object\n  Bravo = Data.define(:charlie)\nend\n";
        assert_eq!(contexts(src), NONE);
    }

    /// Accepted diff 1: each class has only its own comments. The gem merges
    /// the comment lists of structurally equal nodes, so there the second
    /// `Bravo` borrows the first one's trailing comment as a leading one and
    /// is not reported.
    #[test]
    fn identical_classes_do_not_share_comments() {
        let src = "\
            # Holds things together
            module Alfa
              class Bravo
                x
                # trailing words here
              end

              class Bravo
                x
              end
            end
        ";
        let lines: Vec<Vec<u32>> = smells(&DETECTOR, src)
            .into_iter()
            .map(|w| w.lines)
            .collect();
        assert_eq!(lines, [vec![3], vec![8]]);
    }
}
