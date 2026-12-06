//! A `yield` that passes more than `max_params` arguments to the block.
//!
//! ref: lib/reek/smell_detectors/long_yield_list.rb

use super::prelude::*;

/// ref: long_yield_list.rb#MAX_ALLOWED_PARAMS_KEY
const MAX_ALLOWED_PARAMS_KEY: &str = "max_params";
/// ref: long_yield_list.rb#DEFAULT_MAX_ALLOWED_PARAMS
const DEFAULT_MAX_ALLOWED_PARAMS: i64 = 3;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "LongYieldList",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: long_yield_list.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(
        MAX_ALLOWED_PARAMS_KEY,
        Value::Int(DEFAULT_MAX_ALLOWED_PARAMS),
    );
    m
}

/// `local_nodes` does not stop at a nested `def`, so its yields count here
/// too.
///
/// ref: long_yield_list.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let max_allowed_params = s.int_value(MAX_ALLOWED_PARAMS_KEY);
    s.context()
        .local_nodes(&[Kind::Yield], &[])
        .into_iter()
        .filter(|yield_node| {
            i64::try_from(yield_node.args().len()).unwrap_or(i64::MAX) > max_allowed_params
        })
        .map(|yield_node| {
            let count = yield_node.args().len();
            s.smell_warning(
                vec![yield_node.line()],
                format!("yields {count} parameters"),
                vec![("count", json!(count))],
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/long_yield_list_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo(charlie, delta, echo, foxtrot)
          yield charlie, delta, echo, foxtrot
        end
      end
";
        let found = smells(&DETECTOR, src.strip_prefix('\n').unwrap());
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "LongYieldList");
        assert_eq!(w.lines, vec![3]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.message, "yields 4 parameters");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("count".to_string(), json!(4))]);
    }

    /// ref: spec/reek/smell_detectors/long_yield_list_spec.rb:24
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo(charlie, delta, echo, foxtrot)
          yield charlie, delta, echo, foxtrot
        end

        def golf(hotel, india, juliett, kilo)
          yield hotel, india, juliett, kilo
        end
      end
";
        let found = smells(&DETECTOR, src.strip_prefix('\n').unwrap());
        let got: Vec<(&str, &[u32])> = found
            .iter()
            .map(|w| (w.context.as_str(), w.lines.as_slice()))
            .collect();
        assert_eq!(got, [("Alfa#bravo", &[3][..]), ("Alfa#golf", &[7][..])]);
    }

    /// ref: spec/reek/smell_detectors/long_yield_list_spec.rb:42
    #[test]
    fn does_not_report_yield_with_3_parameters() {
        let src = "def alfa(bravo, charlie, delta)\n  yield bravo, charlie, delta\nend\n";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    #[test]
    fn reports_each_long_yield_on_its_own_line() {
        let src = "def alfa\n  yield 1, 2, 3, 4\n  yield 1, 2, 3, 4, 5\n  yield 1\nend\n";
        let found = smells(&DETECTOR, src);
        let got: Vec<(&[u32], &str)> = found
            .iter()
            .map(|w| (w.lines.as_slice(), w.message.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (&[2][..], "yields 4 parameters"),
                (&[3][..], "yields 5 parameters")
            ]
        );
        let found = smells_with(&DETECTOR, src, &opts(&[("max_params", Value::Int(4))]));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn counts_yields_in_nested_methods_for_the_outer_one_too() {
        let src = "def alfa\n  def bravo\n    yield 1, 2, 3, 4\n  end\nend\n";
        let found = smells(&DETECTOR, src);
        let got: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(got, ["alfa", "alfa#bravo"]);
    }
}
