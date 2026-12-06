//! A method parameter the method never uses.
//!
//! ref: lib/reek/smell_detectors/unused_parameters.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UnusedParameters",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: unused_parameters.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let ctx = s.context();
    // A bare `super` passes every parameter on.
    if ctx.uses_super_with_implicit_arguments() {
        return Vec::new();
    }
    ctx.unused_params()
        .into_iter()
        .map(|param| {
            let name = param.name().into_owned();
            s.smell_warning(
                vec![s.source_line()],
                format!("has unused parameter '{name}'"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn names(src: &str) -> Vec<String> {
        smells(&DETECTOR, src)
            .iter()
            .filter_map(|w| w.parameter("name").and_then(|v| v.as_str()))
            .map(str::to_string)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(bravo)
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UnusedParameters");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "has unused parameter 'bravo'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("bravo"))]);
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:21
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      def alfa(bravo, charlie)
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].lines, vec![2]);
        assert_eq!(found[0].parameter("name"), Some(&json!("bravo")));
        assert_eq!(found[1].lines, vec![2]);
        assert_eq!(found[1].parameter("name"), Some(&json!("charlie")));
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:32
    #[test]
    fn reports_nothing_for_no_parameters() {
        assert_eq!(names("def alfa; end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:37
    #[test]
    fn reports_nothing_for_used_parameter() {
        assert_eq!(names("def alfa(bravo); bravo; end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:42
    #[test]
    fn reports_1_used_and_2_unused_parameters() {
        assert_eq!(
            names("def alfa(bravo, charlie, delta); bravo end"),
            ["charlie", "delta"]
        );
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:51
    #[test]
    fn reports_nothing_for_parameters_prefixed_with_underscore() {
        assert_eq!(names("def alfa(_bravo); end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:56
    #[test]
    fn reports_nothing_for_self_assignment() {
        assert_eq!(
            names("def alfa(bravo); bravo += 1; end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:61
    #[test]
    fn reports_nothing_for_use_in_a_rescue() {
        let src =
            "def alfa(bravo = 3); puts \"nothing\"; rescue; retry if bravo -= 1 > 0; raise; end";
        assert_eq!(names(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:67
    #[test]
    fn reports_nothing_with_implicit_super_arguments() {
        assert_eq!(names("def alfa(*bravo); super; end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:72
    #[test]
    fn reports_explicit_super_without_arguments() {
        assert_eq!(names("def alfa(*bravo); super(); end"), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:77
    #[test]
    fn reports_nothing_when_explicitly_passing_all_arguments() {
        assert_eq!(
            names("def alfa(*bravo); super(*bravo); end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:82
    #[test]
    fn reports_nothing_for_super_in_a_nested_context() {
        assert_eq!(
            names("def alfa(*bravo); charlie(super); end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:89
    #[test]
    fn reports_nothing_for_anonymous_parameter() {
        assert_eq!(names("def alfa(_); end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:94
    #[test]
    fn reports_nothing_for_anonymous_splat() {
        assert_eq!(names("def alfa(*); end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:99
    #[test]
    fn reports_nothing_for_anonymous_double_splat() {
        assert_eq!(names("def alfa(**); end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:104
    #[test]
    fn reports_nothing_for_nil_keyword_parameter() {
        assert_eq!(names("def alfa(**nil); end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:111
    #[test]
    fn reports_nothing_for_used_splat() {
        assert_eq!(names("def alfa(*bravo); bravo; end"), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:116
    #[test]
    fn reports_unused_double_splat() {
        assert_eq!(names("def alfa(**bravo); end"), ["bravo"]);
    }

    /// ref: spec/reek/smell_detectors/unused_parameters_spec.rb:121
    #[test]
    fn reports_nothing_for_used_double_splat() {
        assert_eq!(names("def alfa(**bravo); bravo; end"), Vec::<String>::new());
    }

    #[test]
    fn ignores_block_and_forwarded_parameters() {
        assert_eq!(names("def alfa(&b); end"), Vec::<String>::new());
        assert_eq!(names("def alfa(...); end"), Vec::<String>::new());
        assert_eq!(names("def alfa(a, ...); end"), ["a"]);
    }

    #[test]
    fn ignores_the_no_block_parameter() {
        // `&nil` (Ruby 3.4+, accepted diff 18) names nothing; the gem cannot
        // parse it. Like `&block`, it is not an argument.
        assert_eq!(names("def alfa(&nil); end"), Vec::<String>::new());
        assert_eq!(names("def alfa(a, &nil); end"), ["a"]);
    }

    #[test]
    fn reports_singleton_methods_and_destructured_parameters() {
        let found = smells(&DETECTOR, "def self.alfa((a, b), c); b; end");
        assert_eq!(
            found
                .iter()
                .map(|w| (w.context.as_str(), w.message.as_str()))
                .collect::<Vec<_>>(),
            [
                ("self.alfa", "has unused parameter 'a'"),
                ("self.alfa", "has unused parameter 'c'")
            ]
        );
    }
}
