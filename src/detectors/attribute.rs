//! A public writable attribute: `attr_writer`, `attr_accessor` or
//! `attr :foo, true`.
//!
//! ref: lib/reek/smell_detectors/attribute.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "Attribute",
    contexts: &[Kind::Sym],
    extra_defaults: defaults,
    sniff,
};

/// ref: attribute.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    attributes_in_context(s)
        .into_iter()
        .map(|line| s.smell_warning(vec![line], "is a writable attribute", Vec::new()))
        .collect()
}

/// The line of the attribute's Symbol, if the attribute is public.
///
/// ref: attribute.rb#attributes_in_context
fn attributes_in_context(s: &Sniff<'_, '_>) -> Option<u32> {
    if s.context().visibility == Visibility::Public {
        Some(s.exp().line())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    /// No warnings, as a list `contexts` can be compared with.
    const NONE: [&str; 0] = [];

    fn contexts(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| w.context)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              attr_writer :bravo
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "Attribute");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.message, "is a writable attribute");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:20
    #[test]
    fn does_count_all_occurrences() {
        let src = "\
            class Alfa
              attr_writer :bravo
              attr_writer :charlie
            end
        ";
        let found: Vec<(String, Vec<u32>)> = smells(&DETECTOR, src)
            .into_iter()
            .map(|w| (w.context, w.lines))
            .collect();
        assert_eq!(
            found,
            [
                ("Alfa#bravo".to_string(), vec![2]),
                ("Alfa#charlie".to_string(), vec![3])
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:33
    #[test]
    fn records_nothing_with_no_attributes() {
        let src = "\
            class Alfa
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:43
    #[test]
    fn records_nothing_for_attribute_readers() {
        let src = "\
            class Alfa
              attr :bravo
              attr_reader :charlie
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:54
    #[test]
    fn records_writer_attribute() {
        let src = "\
            class Alfa
              attr_writer :bravo
            end
        ";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:64
    #[test]
    fn does_not_record_writer_attribute_if_suppressed_with_a_preceding_code_comment() {
        let src = "\
            class Alfa
              # :reek:Attribute
              attr_writer :bravo
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:75
    #[test]
    fn records_attr_writer_attribute_in_a_module() {
        let src = "\
            module Mod
              attr_writer :bravo
            end
        ";
        assert_eq!(contexts(src), ["Mod#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:85
    #[test]
    fn records_accessor_attribute() {
        let src = "\
            class Alfa
              attr_accessor :bravo
            end
        ";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:95
    #[test]
    fn records_attr_defining_a_writer() {
        let src = "\
            class Alfa
              attr :bravo, true
            end
        ";
        // `true` is an argument too, but not a Symbol context.
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:105
    #[test]
    fn does_not_record_protected_attributes() {
        let src = "\
            class Alfa
              protected
              attr_writer :alfa
              attr_accessor :bravo
              attr :charlie
              attr :delta, true
              attr_reader :echo
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:120
    #[test]
    fn does_not_record_private_attributes() {
        let src = "\
            class Alfa
              private
              attr_writer :alfa
              attr_accessor :bravo
              attr :charlie
              attr :delta, true
              attr_reader :echo
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:135
    #[test]
    fn records_attr_writer_defined_in_public_section() {
        let src = "\
            class Alfa
              private
              public
              attr_writer :bravo
            end
        ";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:147
    #[test]
    fn records_attr_writer_after_switching_visibility_to_public() {
        let src = "\
            class Alfa
              private
              attr_writer :bravo
              public :bravo
            end
        ";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:159
    #[test]
    fn resets_visibility_in_new_contexts() {
        let src = "\
            class Alfa
              private
              attr_writer :bravo
            end

            class Charlie
              attr_writer :delta
            end
        ";
        assert_eq!(contexts(src), ["Charlie#delta"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:174
    #[test]
    fn records_attr_writer_defining_a_class_attribute() {
        let src = "\
            class Alfa
              class << self
                attr_writer :bravo
              end
            end
        ";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/attribute_spec.rb:186
    #[test]
    fn does_not_record_private_class_attributes() {
        let src = "\
            class Alfa
              class << self
                private
                attr_writer :bravo
              end
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// Each Symbol argument is a context, reported on its own line.
    #[test]
    fn reports_each_symbol_on_its_line() {
        let src = "class Alfa\n  attr_accessor :bravo,\n    :charlie, 'delta'\nend\n";
        let found: Vec<(String, Vec<u32>)> = smells(&DETECTOR, src)
            .into_iter()
            .map(|w| (w.context, w.lines))
            .collect();
        assert_eq!(
            found,
            [
                ("Alfa#bravo".to_string(), vec![2]),
                ("Alfa#charlie".to_string(), vec![3])
            ]
        );
    }
}
