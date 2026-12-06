//! A module that defines `initialize`.
//!
//! ref: lib/reek/smell_detectors/module_initialize.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "ModuleInitialize",
    contexts: &[Kind::Module],
    extra_defaults: defaults,
    sniff,
};

/// One warning at most: the gem returns from the loop at the first
/// `initialize`.
///
/// ref: module_initialize.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    // `defined_instance_methods` holds attributes too, so `attr_writer
    // :initialize` counts as well.
    let found = s
        .tree
        .defined_instance_methods(s.ctx, None)
        .into_iter()
        .any(|node| s.tree.get(node).name() == "initialize");
    if !found {
        return Vec::new();
    }
    vec![s.smell_warning(vec![s.source_line()], "has initialize method", Vec::new())]
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "\
            module Alfa
              def initialize; end
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "ModuleInitialize");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has initialize method");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:21
    #[test]
    fn reports_nothing_for_a_method_with_a_different_name() {
        let src = "\
            module Alfa
              def bravo; end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:31
    #[test]
    fn reports_nothing_for_initialize_in_a_nested_class() {
        let src = "\
            module Alfa
              class Bravo
                def initialize; end
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:43
    #[test]
    fn reports_nothing_for_initialize_in_a_nested_struct_class() {
        let src = "\
            module Alfa
              Bravo = Struct.new(:charlie) do
                def initialize; end
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:55
    #[test]
    fn reports_nothing_for_initialize_in_a_nested_dynamic_class() {
        let src = "\
            module Alfa
              def self.bravo
                Class.new do
                  def initialize; end
                end
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:69
    #[test]
    fn reports_nothing_for_initialize_in_a_nested_data_class() {
        let src = "\
            module Alfa
              Bravo = Data.define(:charlie) do
                def initialize; end
              end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/module_initialize_spec.rb:81
    #[test]
    fn can_be_disabled_via_comment() {
        let src = "\
            # :reek:ModuleInitialize
            module Alfa
              def initialize; end
            end
        ";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// `defined_instance_methods` holds attributes: their name is the Symbol.
    #[test]
    fn reports_an_attribute_named_initialize_once() {
        let src = "module Alfa\n  attr_writer :initialize\n  def initialize; end\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![1]);
        let src = "module Alfa\n  def self.initialize; end\n  attr_writer 'initialize'\nend\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
