//! An instance method that does not depend on the state of the instance.
//!
//! ref: lib/reek/smell_detectors/utility_function.rb
//!
//! A method that refers to `self`, but to another object more often, is a
//! `FeatureEnvy` instead.

use super::prelude::*;

const PUBLIC_METHODS_ONLY_KEY: &str = "public_methods_only";
const PUBLIC_METHODS_ONLY_DEFAULT: bool = false;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UtilityFunction",
    contexts: &[Kind::Def],
    extra_defaults,
    sniff,
};

/// ref: utility_function.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(
        PUBLIC_METHODS_ONLY_KEY,
        Value::Bool(PUBLIC_METHODS_ONLY_DEFAULT),
    );
    m
}

/// ref: utility_function.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let context = s.context();
    if context.singleton_method() || context.module_function() {
        return Vec::new();
    }
    if context.references_self() {
        return Vec::new();
    }
    if num_helper_methods(s) == 0 {
        return Vec::new();
    }
    if ignore_method(s) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        "doesn't depend on instance state (maybe move it to another class?)",
        Vec::new(),
    )]
}

/// ref: utility_function.rb#num_helper_methods
fn num_helper_methods(s: &Sniff<'_, '_>) -> usize {
    s.context().local_nodes(&[Kind::Send], &[]).len()
}

/// ref: utility_function.rb#ignore_method?
fn ignore_method(s: &Sniff<'_, '_>) -> bool {
    s.context().non_public_visibility()
        && !matches!(
            s.value(PUBLIC_METHODS_ONLY_KEY),
            Value::Null | Value::Bool(false)
        )
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    fn contexts(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| w.context)
            .collect()
    }

    fn public_only() -> Map {
        opts(&[(PUBLIC_METHODS_ONLY_KEY, Value::Bool(true))])
    }

    #[test]
    fn has_the_gem_defaults() {
        let keys = DETECTOR.configuration_keys();
        assert_eq!(keys, ["enabled", "exclude", "public_methods_only"]);
        assert_eq!(
            DETECTOR.default_config().get(PUBLIC_METHODS_ONLY_KEY),
            Some(&Value::Bool(false))
        );
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(bravo)
        bravo.charlie.delta
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UtilityFunction");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "alfa");
        assert_eq!(
            w.message,
            "doesn't depend on instance state (maybe move it to another class?)"
        );
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:21-96
    #[test]
    fn does_not_report_these() {
        for src in [
            // :21 a local call in a param initializer
            "def alfa(bravo = charlie) bravo.to_s end",
            // :26 usages of self
            "def alfa(bravo); alfa.bravo(self); end",
            // :31 self reference within a dstr
            "def alfa(bravo); \"#{self} #{bravo}\"; end",
            // :36 calls to self within a dstr
            "def alfa(bravo); \"#{self.gsub(/charlie/, /delta/)}\"; end",
            // :42 a method that calls super
            "def alfa(bravo) super; bravo.to_s; end",
            // :47 super with arguments
            "def alfa(bravo) super(bravo); bravo.to_s; end",
            // :68 empty method
            "def alfa(bravo); end",
            // :73 literal
            "def alfa; 3; end",
            // :78 instance variable reference
            "def alfa; @bravo; end",
            // :83 vcall
            "def alfa; bravo; end",
            // :88 references to self
            "def alfa; self; end",
            // :93 an ivar reference within a block
            "def alfa(bravo) bravo.each { @charlie = 3} end",
        ] {
            assert_eq!(contexts(src), Vec::<String>::new(), "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:52
    #[test]
    fn recognises_a_deep_call() {
        let src = "
        class Alfa
          def bravo(charlie)
            charlie.each { |delta| foxtrot(delta) }
          end

          def foxtrot(golf)
            @india << golf
          end
        end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:98
    #[test]
    fn reports_a_call_to_a_constant() {
        assert_eq!(contexts("def simple(arga) FIELDS[arga] end"), ["simple"]);
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:104-114
    #[test]
    fn does_not_report_singleton_methods() {
        for scope in ["class", "module"] {
            let src = format!(
                "{scope} Alfa; class << self; def bravo(charlie) charlie.to_s; end; end; end"
            );
            assert_eq!(contexts(&src), Vec::<String>::new(), "{src}");
            let src = format!("{scope} Alfa; def self.bravo(charlie) charlie.to_s; end; end");
            assert_eq!(contexts(&src), Vec::<String>::new(), "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:117
    #[test]
    fn does_not_report_module_function_with_multiple_arguments() {
        let src = "
          class Alfa
            def bravo(charlie) charlie.to_s; end
            def delta(echo) echo.to_s; end
            module_function :bravo, :delta
          end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:129
    #[test]
    fn does_not_report_module_functions_defined_by_earlier_modifier() {
        let src = "
          module Alfa
            module_function
            def bravo(charlie) charlie.to_s; end
          end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:140
    #[test]
    fn reports_functions_preceded_by_canceled_modifier() {
        let src = "
          module Alfa
            module_function
            public
            def bravo(charlie) charlie.to_s; end
          end
";
        assert_eq!(contexts(src), ["Alfa#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:152
    #[test]
    fn does_not_report_when_module_function_is_called_in_separate_scope() {
        let src = "
          class Alfa
            def bravo(charlie) charlie.to_s; end
            begin
              module_function :bravo
            end
          end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:167
    #[test]
    fn reports_on_the_refined_class() {
        let src = "
        module Alfa
          refine Bravo do
            def bravo(charlie)
              charlie.delta.echo
            end
          end
        end
";
        assert_eq!(contexts(src), ["Bravo#bravo"]);
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:183, :196
    #[test]
    fn reports_private_and_protected_methods() {
        for modifier in ["private", "protected"] {
            let src = format!(
                "
        class Alfa
          {modifier}
          def bravo(charlie)
            charlie.delta.echo
          end
        end
"
            );
            assert_eq!(contexts(&src), ["Alfa#bravo"], "{modifier}");
        }
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:216
    #[test]
    fn public_methods_only_still_reports_public_methods() {
        let src = "
          class Alfa
            def bravo(charlie)
              charlie.delta.echo
            end
          end
";
        let found = smells_with(&DETECTOR, src, &public_only());
        assert_eq!(
            found.iter().map(|w| w.context.as_str()).collect::<Vec<_>>(),
            ["Alfa#bravo"]
        );
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:230-280
    #[test]
    fn public_methods_only_skips_non_public_methods() {
        for modifier in ["private", "protected"] {
            for src in [
                format!(
                    "
          class Alfa
            {modifier}
            def bravo(charlie)
              charlie.delta.echo
            end
          end
"
                ),
                format!(
                    "
          class Alfa
            {modifier} def bravo(charlie)
              charlie.delta.echo
            end
          end
"
                ),
            ] {
                assert_eq!(
                    smells_with(&DETECTOR, &src, &public_only()),
                    vec![],
                    "{src}"
                );
            }
        }
    }

    /// ref: spec/reek/smell_detectors/utility_function_spec.rb:285, :298
    #[test]
    fn disabling_with_a_comment() {
        let src = "
        class Alfa
          # :reek:UtilityFunction
          def bravo(charlie)
            charlie.delta.echo
          end
        end
";
        assert_eq!(contexts(src), Vec::<String>::new());
        let src = "
        class Alfa
          # :reek:UtilityFunction
          private def bravo(charlie)
            charlie.delta.echo
          end
        end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }

    /// A source comment can switch `public_methods_only` on for one method.
    #[test]
    fn public_methods_only_via_a_comment() {
        let src = "
        class Alfa
          # :reek:UtilityFunction { public_methods_only: true }
          private def bravo(charlie)
            charlie.delta.echo
          end
        end
";
        assert_eq!(contexts(src), Vec::<String>::new());
    }
}
