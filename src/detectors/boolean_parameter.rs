//! A parameter whose default value is `true` or `false`: the caller picks the
//! method's execution path.
//!
//! ref: lib/reek/smell_detectors/boolean_parameter.rb

use super::prelude::*;

/// ref: boolean_parameter.rb#BOOLEAN_VALUES
const BOOLEAN_VALUES: &[Kind] = &[Kind::True, Kind::False];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "BooleanParameter",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: boolean_parameter.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    s.context()
        .default_assignments()
        .into_iter()
        .filter(|(_, value)| value.is_some_and(|v| BOOLEAN_VALUES.contains(&v.kind)))
        .map(|(parameter, _)| {
            s.smell_warning(
                vec![s.source_line()],
                format!("has boolean parameter '{parameter}'"),
                vec![("parameter", json!(parameter))],
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn parameters(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .iter()
            .map(|w| {
                w.parameter("parameter")
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let found = smells(&DETECTOR, "      def alfa(bravo = true)\n      end\n");
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "BooleanParameter");
        assert_eq!(w.lines, vec![1]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "has boolean parameter 'bravo'");
        assert_eq!(w.source, "string");
        assert_eq!(
            w.parameters,
            vec![("parameter".to_string(), json!("bravo"))]
        );
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:21
    #[test]
    fn does_count_all_occurrences() {
        let src = "      def alfa(bravo = true, charlie = true)\n      end\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|w| w.lines == vec![1] && w.context == "alfa")
        );
        assert_eq!(parameters(src), ["bravo", "charlie"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:33
    #[test]
    fn reports_a_parameter_defaulted_to_false() {
        assert_eq!(parameters("def alfa(bravo = false) end"), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:38
    #[test]
    fn reports_two_parameters_defaulted_to_booleans_in_a_mixed_parameter_list() {
        let src = "def alfa(bravo, charlie = true, delta = false, &echo) end";
        assert_eq!(parameters(src), ["charlie", "delta"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:47
    #[test]
    fn reports_keyword_parameters_defaulted_to_booleans() {
        let src = "def alfa(bravo: true, charlie: false) end";
        assert_eq!(parameters(src), ["bravo", "charlie"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:54
    #[test]
    fn does_not_report_regular_parameters() {
        assert_eq!(
            parameters("def alfa(bravo, charlie) end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:59
    #[test]
    fn does_not_report_array_decomposition_parameters() {
        assert_eq!(
            parameters("def alfa((bravo, charlie)) end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:64
    #[test]
    fn does_not_report_keyword_parameters_with_no_default() {
        assert_eq!(
            parameters("def alfa(bravo:, charlie:) end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:69
    #[test]
    fn does_not_report_keyword_parameters_with_non_boolean_default() {
        let src = "def alfa(bravo: 42, charlie: \"32\") end";
        assert_eq!(parameters(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:76
    #[test]
    fn reports_a_singleton_method_parameter_defaulted_to_true() {
        assert_eq!(parameters("def self.alfa(bravo = true) end"), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:81
    #[test]
    fn reports_a_singleton_method_parameter_defaulted_to_false() {
        assert_eq!(parameters("def self.alfa(bravo = false) end"), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/boolean_parameter_spec.rb:86
    #[test]
    fn reports_two_singleton_method_parameters_defaulted_to_booleans() {
        let src = "def self.alfa(bravo, charlie = true, delta = false, &echo) end";
        assert_eq!(parameters(src), ["charlie", "delta"]);
    }

    #[test]
    fn does_not_report_parameters_defaulted_to_other_values() {
        let src = "def alfa(bravo = nil, charlie = !true, delta = (true)) end";
        assert_eq!(parameters(src), Vec::<String>::new());
    }
}
