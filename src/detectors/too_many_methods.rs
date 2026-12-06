//! A class with more than `max_methods` instance methods.
//!
//! ref: lib/reek/smell_detectors/too_many_methods.rb

use super::prelude::*;

const MAX_ALLOWED_METHODS_KEY: &str = "max_methods";
const DEFAULT_MAX_METHODS: i64 = 15;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "TooManyMethods",
    contexts: &[Kind::Class],
    extra_defaults,
    sniff,
};

/// ref: too_many_methods.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_ALLOWED_METHODS_KEY, Value::Int(DEFAULT_MAX_METHODS));
    m.insert(super::EXCLUDE_KEY, Value::Array(Vec::new()));
    m
}

/// ref: too_many_methods.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    // The gem counts the `def` nodes in the class body, so a `def` inside
    // `class << self` or inside another method counts too.
    let actual = s.context().node_instance_methods().len();
    let actual = i64::try_from(actual).unwrap_or(i64::MAX);
    if actual <= max_allowed_methods(s) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has at least {actual} methods"),
        vec![("count", json!(actual))],
    )]
}

/// ref: too_many_methods.rb#max_allowed_methods
fn max_allowed_methods(s: &Sniff<'_, '_>) -> i64 {
    s.int_value(MAX_ALLOWED_METHODS_KEY)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/too_many_methods_spec.rb:7
    fn config() -> Map {
        opts(&[(MAX_ALLOWED_METHODS_KEY, Value::Int(3))])
    }

    #[test]
    fn default_config_matches_the_gem() {
        let keys = DETECTOR.configuration_keys();
        assert_eq!(keys, ["enabled", "exclude", "max_methods"]);
        let config = DETECTOR.default_config();
        assert_eq!(config.get("max_methods"), Some(&Value::Int(15)));
        assert_eq!(config.get("exclude"), Some(&Value::Array(Vec::new())));
    }

    /// ref: spec/reek/smell_detectors/too_many_methods_spec.rb:11
    #[test]
    fn reports_the_right_values() {
        let src = "\
            class Alfa
              def bravo; end
              def charlie; end
              def delta; end
              def echo; end
            end
        ";
        let found = smells_with(&DETECTOR, src, &config());
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "TooManyMethods");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(w.message, "has at least 4 methods");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("count".to_string(), json!(4))]);
    }

    /// ref: spec/reek/smell_detectors/too_many_methods_spec.rb:29
    #[test]
    fn does_not_report_if_we_stay_below_max_methods() {
        let src = "\
            class Alfa
              def bravo; end
              def charlie; end
              def delta; end
            end
        ";
        assert_eq!(smells_with(&DETECTOR, src, &config()), vec![]);
    }

    /// ref: spec/reek/smell_detectors/too_many_methods_spec.rb:41
    #[test]
    fn stops_at_a_nested_module() {
        let src = "\
            class Alfa
              def bravo; end
              def charlie; end

              module Hidden
                def delta; end
                def echo; end
              end
            end
        ";
        assert_eq!(smells_with(&DETECTOR, src, &config()), vec![]);
    }

    #[test]
    fn counts_defs_in_singleton_class_but_not_singleton_methods() {
        let src = "class Alfa\n  def a; end\n  def self.b; end\n  class << self\n    def c; end\n  end\n  \
                   def d\n    def e; end\n  end\nend\n";
        let found = smells_with(&DETECTOR, src, &config());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "has at least 4 methods");
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
