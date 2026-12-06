//! A method that refers to another object more often than to `self`.
//!
//! ref: lib/reek/smell_detectors/feature_envy.rb
//!
//! A method that does not refer to `self` at all is a `UtilityFunction`
//! instead.

use super::prelude::*;
use crate::context::ObjectRefs;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "FeatureEnvy",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: feature_envy.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let context = s.context();
    if context.singleton_method() || context.module_function() {
        return Vec::new();
    }
    if !context.references_self() {
        return Vec::new();
    }
    envious_receivers(&context.refs)
        .into_iter()
        .map(|(name, lines)| {
            // Only references to `self` lack a line, and `self` is never
            // envied: when it is among the most popular, nothing is.
            let lines = lines.iter().flatten().copied().collect();
            s.smell_warning(
                lines,
                format!("refers to '{name}' more than self (maybe move it to another class?)"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

/// ref: feature_envy.rb#envious_receivers
fn envious_receivers(refs: &ObjectRefs) -> Vec<(&str, &[Option<u32>])> {
    if refs.self_is_max() {
        return Vec::new();
    }
    refs.most_popular()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn names(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .iter()
            .map(|w| {
                w.parameter("name")
                    .and_then(|v| v.as_str())
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    fn reeks(src: &str) -> bool {
        !smells(&DETECTOR, src).is_empty()
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo(charlie)
          (charlie.delta - charlie.echo) * foxtrot
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "FeatureEnvy");
        assert_eq!(w.lines, vec![4, 4]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(
            w.message,
            "refers to 'charlie' more than self (maybe move it to another class?)"
        );
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("charlie"))]);
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:24
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo(charlie)
          (charlie.delta - charlie.echo) * foxtrot
        end

        def golf(hotel)
          (hotel.india + hotel.juliett) * kilo
        end
      end
";
        let found = smells(&DETECTOR, src);
        let got: Vec<(Vec<u32>, String)> = found
            .iter()
            .map(|w| (w.lines.clone(), w.parameter("name").unwrap().to_string()))
            .collect();
        assert_eq!(
            got,
            vec![
                (vec![4, 4], "\"charlie\"".to_string()),
                (vec![8, 8], "\"hotel\"".to_string())
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:42-105
    #[test]
    fn does_not_report_these() {
        for src in [
            // :42 use of self
            "def alfa; self.to_s + self.to_i; end",
            // :47 vcall with no argument
            "def alfa; bravo; end",
            // :52 single use
            "def alfa(bravo); bravo.charlie(@delta); end",
            // :57 return value
            "def alfa(bravo); bravo.charlie(@delta); bravo; end",
            // :62 global variables
            "def alfa; $bravo.to_a; $bravo[@charlie]; end",
            // :67 class methods
            "def alfa; self.class.bravo(self); end",
            // :72 single use of an ivar
            "def alfa; @bravo.to_a; end",
            // :77 returning an ivar
            "def alfa; @bravo.to_a; @bravo; end",
            // :82 ivar usage in a parameter
            "def alfa; @bravo.charlie + delta(@bravo) - echo(@bravo) end",
            // :87 single use of an lvar
            "def alfa; bravo = @charlie; bravo.to_a; end",
            // :92 returning an lvar
            "def alfa; bravo = @charlie; bravo.to_a; lv end",
            // :97 lvar usage in a parameter
            "def alfa; bravo = @item; bravo.charlie + delta(bravo) - echo(bravo); end",
            // :102 parameter method called with super
            "def alfa(bravo) super(bravo.to_s); end",
        ] {
            assert!(!reeks(src), "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:107
    #[test]
    fn reports_parameter_method_called_with_super_and_elsewhere() {
        assert!(reeks(
            "def alfa(bravo) bravo.charley; super(bravo.to_s); end"
        ));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:112
    #[test]
    fn ignores_multiple_ivars() {
        let src = "
      def func
        @alfa.charlie
        @alfa.delta

        @bravo.echo
        @bravo.foxtrot
      end
";
        assert!(!reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:126
    #[test]
    fn report_highest_affinity() {
        let src = "
      def alfa
        bravo = @charlie
        delta = 0
        delta += bravo.echo
        delta += bravo.foxtrot
        delta *= 1.15
      end
";
        assert_eq!(names(src), ["delta"]);
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:142
    #[test]
    fn reports_multiple_affinities() {
        let src = "
      def alfa
        bravo = @charlie
        delta = 0
        delta += bravo.echo
        delta += bravo.foxtrot
      end
";
        let mut found = names(src);
        found.sort();
        assert_eq!(found, ["bravo", "delta"]);
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:157, :168
    /// (`reek_only_of(:DuplicateMethodCall)`: no FeatureEnvy)
    #[test]
    fn is_not_fooled_by_duplication_and_counts_local_calls() {
        let src = "
      def alfa(bravo)
        @charlie.delta(bravo.echo)
        @foxtrot.delta(bravo.echo)
      end
";
        assert!(!reeks(src));
        let src = "
      def alfa(bravo)
        charlie.delta(bravo.echo)
        foxtrot.delta(bravo.echo)
      end
";
        assert!(!reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:179
    #[test]
    fn reports_many_calls_to_lvar() {
        let src = "
      def alfa
        bravo = @charlie
        bravo.delta + bravo.echo
      end
";
        assert_eq!(names(src), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:190, :201
    #[test]
    fn counts_match_and_op_assign_as_calls() {
        let src = "
      def alfa(bravo)
        charlie(bravo.delta)
        bravo =~ /charlie/
      end
";
        assert!(reeks(src));
        let src = "
      def alfa(bravo)
        charlie(bravo.delta)
        bravo += 1
      end
";
        assert!(reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:212
    #[test]
    fn counts_ivar_assignment_as_call_to_self() {
        let src = "
      def foo
        bravo = charlie(1, 2)

        @delta = bravo.echo
        @foxtrot = bravo.golf
      end
";
        assert!(!reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:225
    #[test]
    fn counts_self_references_correctly() {
        let src = "
      def alfa(bravo)
        bravo.keys.each do |charlie|
          self[charlie] += 3
          self[charlie] = 4
        end
        self
      end
";
        assert!(!reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:239
    #[test]
    fn interprets_shift_correctly() {
        let src = "
      def alfa(bravo)
        if @charlie
          bravo.delta(self)
        else
          bravo << self
        end
      end
";
        assert!(!reeks(src));
    }

    /// ref: spec/reek/smell_detectors/feature_envy_spec.rb:253, :269, :283
    #[test]
    fn does_not_report_class_methods_or_module_functions() {
        let src = "
      class Alfa
        class << self
          def bravo(charlie)
            delta = new(charlie)
            delta.echo
            delta.echo
          end
        end
      end
";
        assert!(!reeks(src));
        let src = "
      class Alfa
        def self.bravo(charlie)
          delta = new(charlie)
          delta.echo
          delta.echo
        end
      end
";
        assert!(!reeks(src));
        let src = "
      module Alfa
        module_function
        def bravo(charlie)
          echo = delta(charlie)
          echo.foxtrot
          echo.foxtrot
        end
      end
";
        assert!(!reeks(src));
    }

    /// Lines come in the order the calls were recorded (arguments before
    /// the call), duplicates kept.
    #[test]
    fn lines_keep_recording_order() {
        let src = "def alfa(a)\n  a.x(\n    a.y)\n  @b\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![3, 2]);
    }
}
