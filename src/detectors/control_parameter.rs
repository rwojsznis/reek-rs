//! A method that tests a parameter's value to choose its execution path.
//!
//! ref: lib/reek/smell_detectors/control_parameter.rb, and the helpers in
//! lib/reek/smell_detectors/control_parameter_helpers/ (one submodule each).

mod call_in_condition_finder;
mod candidate;
mod control_parameter_finder;

use super::prelude::*;
use candidate::Candidate;
use control_parameter_finder::ControlParameterFinder;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "ControlParameter",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: control_parameter.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    control_parameters(s.exp())
        .iter()
        .map(|control_parameter| {
            let argument = control_parameter.name();
            s.smell_warning(
                control_parameter.lines(),
                format!("is controlled by argument '{argument}'"),
                vec![("argument", json!(argument))],
            )
        })
        .collect()
}

/// ref: control_parameter.rb#control_parameters
fn control_parameters(expression: &Node) -> Vec<Candidate<'_>> {
    potential_parameters(expression)
        .into_iter()
        .map(|parameter| {
            let matches = find_matches(expression, parameter);
            Candidate::new(parameter.to_string(), matches)
        })
        .filter(Candidate::smells)
        .collect()
}

/// The parameter names, `&block` included. An anonymous `*`, `**` or `...`
/// has none: the gem's name is `nil`, which no `lvar` matches, so it is
/// left out.
///
/// ref: control_parameter.rb#potential_parameters (`expression.parameter_names`)
fn potential_parameters(expression: &Node) -> Vec<&str> {
    expression
        .parameters()
        .into_iter()
        .filter_map(|p| p.child_str(0))
        .collect()
}

/// ref: control_parameter.rb#find_matches
fn find_matches<'a>(expression: &'a Node, parameter: &str) -> Vec<&'a Node> {
    ControlParameterFinder::new(expression, parameter).find_matches()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn arguments(src: &str) -> Vec<(String, Vec<u32>)> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| {
                let arg = w
                    .parameter("argument")
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string();
                (arg, w.lines)
            })
            .collect()
    }

    fn reeks(src: &str) -> bool {
        !smells(&DETECTOR, src).is_empty()
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(bravo)
        bravo ? true : false
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "ControlParameter");
        assert_eq!(w.lines, vec![3]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "is controlled by argument 'bravo'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("argument".to_string(), json!("bravo"))]);
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:22
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      def alfa(bravo, charlie)
        bravo ? true : false
        charlie ? true : false
      end
";
        assert_eq!(
            arguments(src),
            [
                ("bravo".to_string(), vec![3]),
                ("charlie".to_string(), vec![4])
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:35
    #[test]
    fn does_count_multiple_occurrences_of_the_same_parameter() {
        let src = "
      def alfa(bravo, charlie)
        if bravo
          delta if charlie
        end
        if charlie
          delta if bravo
        end
      end
";
        assert_eq!(
            arguments(src),
            [
                ("bravo".to_string(), vec![3, 7]),
                ("charlie".to_string(), vec![4, 6])
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:53-70
    #[test]
    fn not_used_to_determine_code_path() {
        for src in [
            "def alfa(bravo) @charlie ? bravo : false end",
            "def alfa(bravo) charlie = 27; charlie ? bravo : @delta end",
            "def alfa(bravo) charlie = 1 end",
            "def alfa(bravo) if true then puts bravo end end",
        ] {
            assert!(!reeks(src), "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:75-236
    #[test]
    fn only_used_to_determine_code_path() {
        for src in [
            // :75
            "def alfa(bravo); bravo ? true : false; end",
            // :80
            "def alfa(bravo); charlie.map { |delta| bravo ? delta : \"#{delta}\" }; end",
            // :85
            "def alfa(bravo); charlie if bravo; end",
            // :90
            "def alfa(bravo); charlie unless bravo; end",
            // :95
            "def alfa(bravo); if bravo then charlie end; end",
            // :100
            "def alfa(bravo); if bravo && true then charlie end; end",
            // :105
            "def alfa(bravo); if bravo and true then charlie end; end",
            // :110
            "def alfa(bravo); if true && bravo then charlie end; end",
            // :115
            "def alfa(bravo); if bravo || true then charlie end; end",
            // :120
            "def alfa(bravo); if bravo or true then charlie end; end",
            // :125
            "def alfa(bravo); if (bravo if true) then charlie end; end",
            // :130
            "def alfa(bravo); bravo && charlie; end",
            // :135
            "def alfa(bravo); bravo || charlie; end",
            // :140
            "def alfa(bravo)\n  case bravo\n  when nil then nil\n  else false\n  end\nend\n",
            // :153
            "def nested(bravo)\n  if bravo\n    charlie\n    charlie if bravo\n  end\nend\n",
            // :166
            "def nested(bravo)\n  if true\n    charlie\n    charlie if bravo\n  end\nend\n",
            // :179
            "def alfa(bravo)\n  if true\n    charlie\n  else\n    if bravo\n      delta\n    end\n  end\nend\n",
            // :195
            "def alfa(bravo)\n  if true\n    charlie\n  elsif bravo\n    delta\n  end\nend\n",
            // :209
            "def alfa(bravo); if bravo == charlie then charlie end; end",
            // :214
            "def alfa(bravo); if bravo != charlie then charlie end; end",
            // :219
            "def alfa(bravo); if bravo =~ charlie then charlie end; end",
            // :224
            "def alfa(bravo); if /charlie/ =~ bravo then charlie end; end",
            // :229
            "def alfa(bravo); if /charlie#{bravo}/ =~ delta then charlie end; end",
            // :234
            "def bravo(&charlie); delta(charlie || proc {}); end",
        ] {
            assert!(reeks(src), "{src}");
        }
    }

    /// ref: spec/reek/smell_detectors/control_parameter_spec.rb:241-300
    #[test]
    fn used_besides_determining_code_path() {
        for src in [
            // :241
            "def alfa(bravo); if bravo then charlie(bravo); end end",
            // :246
            "def alfa(bravo); charlie(bravo) if bravo; end",
            // :251
            "def alfa(bravo); charlie(bravo) unless bravo; end",
            // :256
            "def alfa(bravo) if bravo && true then puts bravo end end",
            // :261
            "def alfa(bravo); bravo && charlie(bravo); end",
            // :266
            "def alfa(bravo); bravo || charlie(bravo) end",
            // :271
            "def alfa(bravo) puts bravo; if bravo then charlie end; end",
            // :276
            "def alfa(bravo); if charlie(bravo) then delta end; end",
            // :281
            "def alfa(bravo); if bravo.charlie? then delta end; end",
            // :286
            "def alfa(bravo)\n  case bravo\n  when :charlie\n    puts 'charlie'\n  else\n    puts 'delta'\n  end\n  echo or foxtrot(bravo)\nend\n",
        ] {
            assert!(!reeks(src), "{src}");
        }
    }

    /// Singleton methods are examined too, and anonymous parameters are
    /// skipped.
    #[test]
    fn singleton_methods_and_anonymous_parameters() {
        let src = "def self.alfa(bravo, *, **, &); bravo ? 1 : 2; end";
        assert_eq!(arguments(src), [("bravo".to_string(), vec![1])]);
    }

    /// A `case` without a subject has no condition; a `when` condition
    /// counts as a use in its body.
    #[test]
    fn case_without_a_subject() {
        let src = "def alfa(bravo)\n  case\n  when bravo then 1\n  end\nend\n";
        assert_eq!(arguments(src), Vec::<(String, Vec<u32>)>::new());
    }
}
