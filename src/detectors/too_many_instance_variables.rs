//! A class that assigns more than `max_instance_variables` instance
//! variables.
//!
//! ref: lib/reek/smell_detectors/too_many_instance_variables.rb

use super::prelude::*;
use std::collections::HashSet;

const MAX_ALLOWED_IVARS_KEY: &str = "max_instance_variables";
const DEFAULT_MAX_IVARS: i64 = 4;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "TooManyInstanceVariables",
    contexts: &[Kind::Class],
    extra_defaults,
    sniff,
};

/// ref: too_many_instance_variables.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_ALLOWED_IVARS_KEY, Value::Int(DEFAULT_MAX_IVARS));
    m.insert(super::EXCLUDE_KEY, Value::Array(Vec::new()));
    m
}

/// ref: too_many_instance_variables.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    // `@x ||= ...` is memoization, not state: the `or_asgn` is not searched.
    let variables = s.context().local_nodes(&[Kind::Ivasgn], &[Kind::OrAsgn]);
    let count = variables
        .iter()
        .map(|n| n.name())
        .collect::<HashSet<_>>()
        .len();
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    if count <= max_allowed_ivars(s) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has at least {count} instance variables"),
        vec![("count", json!(count))],
    )]
}

/// ref: too_many_instance_variables.rb#max_allowed_ivars
fn max_allowed_ivars(s: &Sniff<'_, '_>) -> i64 {
    s.int_value(MAX_ALLOWED_IVARS_KEY)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:7
    fn config() -> Map {
        opts(&[(MAX_ALLOWED_IVARS_KEY, Value::Int(2))])
    }

    fn found(src: &str) -> Vec<SmellWarning> {
        smells_with(&DETECTOR, src, &config())
    }

    #[test]
    fn default_config_matches_the_gem() {
        let keys = DETECTOR.configuration_keys();
        assert_eq!(keys, ["enabled", "exclude", "max_instance_variables"]);
        let config = DETECTOR.default_config();
        assert_eq!(config.get("max_instance_variables"), Some(&Value::Int(4)));
        assert_eq!(config.get("exclude"), Some(&Value::Array(Vec::new())));
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:11
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              def bravo
                @charlie = @delta = @echo = 1
              end
            end
        ";
        let found = found(src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "TooManyInstanceVariables");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has at least 3 instance variables");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("count".to_string(), json!(3))]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:28
    #[test]
    fn does_not_report_for_non_excessive_ivars() {
        let src = "\
            class Alfa
              def bravo
                @charlie = @delta = 1
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:40
    #[test]
    fn has_a_configurable_maximum() {
        let src = "\
            # :reek:TooManyInstanceVariables { max_instance_variables: 3 }
            class Alfa
              def bravo
                @charlie = @delta = @echo = 1
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:53
    #[test]
    fn counts_each_ivar_only_once() {
        let src = "\
            class Alfa
              def bravo
                @charlie = @delta = 1
                @charlie = @delta = 1
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:66
    #[test]
    fn does_not_report_memoized_bravo() {
        let src = "\
            class Alfa
              def bravo
                @charlie = @delta = 1
                @echo ||= 1
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:79
    #[test]
    fn does_not_count_ivars_across_inner_classes() {
        let src = "\
            class Alfa
              class Bravo
                def charlie
                  @delta = @echo = 1
                end
              end

              class Hotel
                def india
                  @juliett = 1
                end
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:99
    #[test]
    fn does_not_count_ivars_across_inner_modules_and_classes() {
        let src = "\
            class Alfa
              class Bravo
                def charlie
                  @delta = @echo = 1
                end
              end

              module Foxtrot
                def golf
                  @hotel = 1
                end
              end
            end
        ";
        assert_eq!(found(src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_instance_variables_spec.rb:119
    #[test]
    fn reports_excessive_ivars_across_different_methods() {
        let src = "\
            class Alfa
              def bravo
                @charlie = @delta = 1
              end

              def golf
                @hotel = 1
              end
            end
        ";
        assert_eq!(found(src).len(), 1);
    }

    #[test]
    fn counts_other_assignments_and_only_classes() {
        let src = "class Alfa\n  def b\n    @a += 1\n    @b &&= 2\n    @c, @d = 1, 2\n    @e ||= (@f = 1)\n  end\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 0);
        let found = smells_with(
            &DETECTOR,
            src,
            &opts(&[(MAX_ALLOWED_IVARS_KEY, Value::Int(3))]),
        );
        assert_eq!(found[0].message, "has at least 4 instance variables");
        let src = "module Alfa\n  def b\n    @a = @b = @c = @d = @e = 1\n  end\nend\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
