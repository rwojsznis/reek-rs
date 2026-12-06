//! A class or module with more than `max_constants` constants.
//!
//! ref: lib/reek/smell_detectors/too_many_constants.rb

use super::prelude::*;

const MAX_ALLOWED_CONSTANTS_KEY: &str = "max_constants";
const DEFAULT_MAX_CONSTANTS: i64 = 5;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "TooManyConstants",
    contexts: &[Kind::Class, Kind::Module],
    extra_defaults,
    sniff,
};

/// ref: too_many_constants.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_ALLOWED_CONSTANTS_KEY, Value::Int(DEFAULT_MAX_CONSTANTS));
    m.insert(super::EXCLUDE_KEY, Value::Array(Vec::new()));
    m
}

/// ref: too_many_constants.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let count = s
        .context()
        .local_nodes(&[Kind::Casgn], &[])
        .iter()
        .filter(|node| !node.defines_module())
        .count();
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    if count <= max_allowed_constants(s) {
        return Vec::new();
    }
    build_smell_warning(s, count)
}

/// ref: too_many_constants.rb#max_allowed_constants
fn max_allowed_constants(s: &Sniff<'_, '_>) -> i64 {
    s.int_value(MAX_ALLOWED_CONSTANTS_KEY)
}

/// ref: too_many_constants.rb#build_smell_warning
fn build_smell_warning(s: &Sniff<'_, '_>, count: i64) -> Vec<SmellWarning> {
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has {count} constants"),
        vec![("count", json!(count))],
    )]
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// No warnings, as a list `contexts` can be compared with.
    const NONE: [&str; 0] = [];

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:7
    fn config() -> Map {
        opts(&[(MAX_ALLOWED_CONSTANTS_KEY, Value::Int(2))])
    }

    fn contexts(src: &str) -> Vec<String> {
        smells_with(&DETECTOR, src, &config())
            .into_iter()
            .map(|w| w.context)
            .collect()
    }

    #[test]
    fn default_config_matches_the_gem() {
        let keys = DETECTOR.configuration_keys();
        assert_eq!(keys, ["enabled", "exclude", "max_constants"]);
        let config = DETECTOR.default_config();
        assert_eq!(config.get("max_constants"), Some(&Value::Int(5)));
        assert_eq!(config.get("exclude"), Some(&Value::Array(Vec::new())));
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:11
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              Bravo = Charlie = Delta = 1
            end
        ";
        let found = smells_with(&DETECTOR, src, &config());
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "TooManyConstants");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has 3 constants");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("count".to_string(), json!(3))]);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:26
    #[test]
    fn does_not_report_for_non_excessive_constants() {
        let src = "\
            class Alfa
              Bravo = Charlie = 1
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:36
    #[test]
    fn does_not_report_when_increasing_default() {
        let src = "\
            # :reek:TooManyConstants { max_constants: 3 }
            class Alfa
              Bravo = Charlie = Delta = 1
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:47
    #[test]
    fn does_not_report_when_disabled() {
        let src = "\
            # :reek:TooManyConstants { enabled: false }
            class Alfa
              Bravo = Charlie = Delta = 1
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:58
    #[test]
    fn does_not_account_class_definition() {
        let src = "\
            class Alfa
              Bravo = Charlie = 1
              Delta = Class.new(StandardError)
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:69
    #[test]
    fn does_not_account_struct_definition() {
        let src = "\
            class Alfa
              Bravo = Charlie = 1
              Delta = Struct.new
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:80
    #[test]
    fn counts_each_constant_only_once() {
        let src = "\
            class Alfa
              Bravo = Charlie = 1
            end

            class Delta
              Echo = Foxtrot = 1
            end

            class Golf
              Hotel = India = 1
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:98
    #[test]
    fn does_not_report_outer_module_when_inner_module_suppressed() {
        let src = "\
            module Alfa
              # ignore :reek:TooManyConstants
              module Bravo
                Charlie = Delta = Echo = 1
              end
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:111
    #[test]
    fn counts_each_constant_only_once_for_each_namespace() {
        let src = "\
            module Alfa
              Bravo = Charlie = 1

              class Delta
                Echo = 1
              end
            end
        ";
        assert_eq!(contexts(src), NONE);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:125
    #[test]
    fn reports_for_excessive_constants_inside_a_module() {
        let src = "\
            module Alfa
              Bravo = Charlie = Delta = 1
            end
        ";
        assert_eq!(contexts(src), ["Alfa"]);
    }

    /// ref: spec/reek/smell_detectors/too_many_constants_spec.rb:135
    #[test]
    fn reports_the_full_class_name() {
        let src = "\
            module Alfa
              class Bravo
                Charlie = Delta = Echo = 1
              end
            end
        ";
        assert_eq!(contexts(src), ["Alfa::Bravo"]);
    }

    #[test]
    fn counts_or_assigned_and_multiple_assigned_constants_and_data_is_a_module() {
        let src = "class Alfa\n  B ||= 1\n  C, D = 1, 2\n  E = Data.define(:x)\nend\n";
        let found = smells_with(&DETECTOR, src, &config());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "has 3 constants");
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
