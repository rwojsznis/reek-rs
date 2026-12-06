//! A method with more than `max_params` parameters, the `&block` aside.
//!
//! ref: lib/reek/smell_detectors/long_parameter_list.rb

use super::prelude::*;

/// ref: long_parameter_list.rb#MAX_ALLOWED_PARAMS_KEY
const MAX_ALLOWED_PARAMS_KEY: &str = "max_params";
/// ref: long_parameter_list.rb#DEFAULT_MAX_ALLOWED_PARAMS
const DEFAULT_MAX_ALLOWED_PARAMS: i64 = 3;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "LongParameterList",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// `initialize` may take 5.
///
/// ref: long_parameter_list.rb.default_config
fn extra_defaults() -> Map {
    let mut initialize = Map::new();
    initialize.insert(MAX_ALLOWED_PARAMS_KEY, Value::Int(5));
    let mut overrides = Map::new();
    overrides.insert("initialize", Value::Map(initialize));
    let mut m = Map::new();
    m.insert(
        MAX_ALLOWED_PARAMS_KEY,
        Value::Int(DEFAULT_MAX_ALLOWED_PARAMS),
    );
    m.insert(super::OVERRIDES_KEY, Value::Map(overrides));
    m
}

/// ref: long_parameter_list.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let count = s.exp().arg_names().len();
    if i64::try_from(count).unwrap_or(i64::MAX) <= s.int_value(MAX_ALLOWED_PARAMS_KEY) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has {count} parameters"),
        vec![("count", json!(count))],
    )]
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo(charlie, delta, echo, foxtrot)
        end
      end
";
        let found = smells(&DETECTOR, src.strip_prefix('\n').unwrap());
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "LongParameterList");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.message, "has 4 parameters");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("count".to_string(), json!(4))]);
    }

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:23
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo(charlie, delta, echo, foxtrot)
        end

        def golf(hotel, india, juliett, kilo)
        end
      end
";
        let found = smells(&DETECTOR, src.strip_prefix('\n').unwrap());
        let got: Vec<(&str, &[u32])> = found
            .iter()
            .map(|w| (w.context.as_str(), w.lines.as_slice()))
            .collect();
        assert_eq!(got, [("Alfa#bravo", &[2][..]), ("Alfa#golf", &[5][..])]);
    }

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:39
    #[test]
    fn reports_nothing_for_3_parameters() {
        assert_eq!(
            smells(&DETECTOR, "def alfa(bravo, charlie, delta); end"),
            vec![]
        );
    }

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:44
    #[test]
    fn does_not_count_an_optional_block() {
        let src = "def alfa(bravo, charlie, delta, &block); end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:49
    #[test]
    fn does_not_report_inner_block_with_too_many_parameters() {
        let src = "def alfa(bravo)\n  bravo.each { |charlie, delta, echo, foxtrot| }\nend\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/long_parameter_list_spec.rb:59
    #[test]
    fn reports_4_parameters_with_default_parameters() {
        let src = "def alfa(bravo = 1, charlie = 2, delta = 3, echo = 4); end";
        assert_eq!(smells(&DETECTOR, src).len(), 1);
    }

    #[test]
    fn initialize_may_take_five_unless_configured_otherwise() {
        let src = "class Alfa\n  def initialize(a, b, c, d, e); end\n  def initializer(a, b, c, d, e, f); end\nend\n";
        let found = smells(&DETECTOR, src);
        let got: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(got, ["Alfa#initializer"]);
        assert_eq!(found[0].message, "has 6 parameters");
        let found = smells_with(
            &DETECTOR,
            src,
            &opts(&[("overrides", Value::Map(Map::new()))]),
        );
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn counts_splats_keywords_and_destructuring() {
        let src = "def alfa((bravo, charlie), *, delta:, **echo, &foxtrot); end";
        let found = smells(&DETECTOR, src);
        assert_eq!(found[0].message, "has 5 parameters");
        assert_eq!(smells(&DETECTOR, "def alfa(a, b, c, ...); end").len(), 1);
    }

    #[test]
    fn a_source_comment_sets_the_limit() {
        let src = "# :reek:LongParameterList { max_params: 4 }\ndef alfa(a, b, c, d); end\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
