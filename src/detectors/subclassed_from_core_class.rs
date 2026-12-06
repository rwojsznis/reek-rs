//! A class that inherits from `Array`, `Hash` or `String`.
//!
//! ref: lib/reek/smell_detectors/subclassed_from_core_class.rb

use super::prelude::*;

/// ref: subclassed_from_core_class.rb#CORE_CLASSES
const CORE_CLASSES: &[&str] = &["Array", "Hash", "String"];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "SubclassedFromCoreClass",
    contexts: &[Kind::Class, Kind::Casgn],
    extra_defaults: defaults,
    sniff,
};

/// Checks `class Foo < Bar; end` and `Foo = Class.new(Bar)`.
///
/// ref: subclassed_from_core_class.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let Some(superclass) = s.exp().superclass() else {
        return Vec::new();
    };
    // The gem's `name` is a Symbol for calls, variables and the like
    // (`class Foo < Hash()` is `(send nil :Hash)`), and a Symbol is never
    // `include?`d in a list of Strings. Of the String names, only these
    // node types can spell a bare class name.
    if !matches!(
        superclass.kind,
        Kind::Const | Kind::Casgn | Kind::Class | Kind::Module
    ) {
        return Vec::new();
    }
    sniff_superclass(s, &superclass.name())
}

/// ref: subclassed_from_core_class.rb#sniff_superclass
fn sniff_superclass(s: &Sniff<'_, '_>, superclass_name: &str) -> Vec<SmellWarning> {
    if !CORE_CLASSES.contains(&superclass_name) {
        return Vec::new();
    }
    vec![build_smell_warning(s, superclass_name)]
}

/// ref: subclassed_from_core_class.rb#build_smell_warning
fn build_smell_warning(s: &Sniff<'_, '_>, ancestor_name: &str) -> SmellWarning {
    s.smell_warning(
        vec![s.source_line()],
        format!("inherits from core class '{ancestor_name}'"),
        vec![("ancestor", json!(ancestor_name))],
    )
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

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa < Hash
            end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "SubclassedFromCoreClass");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "inherits from core class 'Hash'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("ancestor".to_string(), json!("Hash"))]);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:21
    #[test]
    fn reports_when_inheriting_from_a_core_class_inside_a_module() {
        let src = "\
            module Alfa
              class Bravo < Hash
              end
            end
        ";
        assert_eq!(contexts(src), ["Alfa::Bravo"]);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:32
    #[test]
    fn does_not_report_when_not_inheriting_from_a_core_class() {
        let src = "\
            class Alfa
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:41
    #[test]
    fn does_not_report_on_coincidental_core_class_names_in_other_namespaces() {
        let src = "\
            class Alfa < Bravo::Array
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:50
    #[test]
    fn reports_if_inner_class_inherit_from_a_core_class() {
        let src = "\
            class Alfa
              Bravo = Class.new(Array)
            end
        ";
        assert_eq!(contexts(src), ["Alfa::Bravo"]);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:60
    #[test]
    fn reports_class_which_inherits_from_core_class_via_class_new() {
        let found = smells(&DETECTOR, "Alfa = Class.new(Array)");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].context, "Alfa");
        assert_eq!(found[0].message, "inherits from core class 'Array'");
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:65
    #[test]
    fn does_not_report_class_which_inherits_from_allowed_class_via_class_new() {
        assert_eq!(contexts("Alfa = Class.new(StandardError)"), NONE);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:70
    #[test]
    fn does_not_report_classes_created_with_struct_new() {
        assert_eq!(contexts("Alfa = Struct.new('Array')"), NONE);
    }

    /// ref: spec/reek/smell_detectors/subclassed_from_core_class_spec.rb:75
    #[test]
    fn does_not_report_class_created_by_another_class_constructor() {
        assert_eq!(contexts("Charlie = Delta.new(Array)"), NONE);
    }

    /// Only a constant spells a class: the gem's `name` of a call or a
    /// Symbol is a Symbol, which never equals a String.
    #[test]
    fn does_not_report_calls_or_symbols_named_like_core_classes() {
        assert_eq!(contexts("class Alfa < Hash(); end"), NONE);
        assert_eq!(contexts("class Alfa < String(x); end"), NONE);
        assert_eq!(contexts("Alfa = Class.new(:Array)"), NONE);
        assert_eq!(contexts("class Alfa < ::Array; end"), NONE);
        assert_eq!(
            contexts("Alfa = Class.new(Array) do\n  def x; end\nend").len(),
            1
        );
        assert_eq!(
            contexts("Alfa = Class.new(String, 1)\nBravo = ::Class.new(Hash)\n"),
            ["Alfa"]
        );
    }
}
