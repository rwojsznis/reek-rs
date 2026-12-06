//! A method with more than `max_statements` statements.
//!
//! ref: lib/reek/smell_detectors/too_many_statements.rb

use super::prelude::*;

const MAX_ALLOWED_STATEMENTS_KEY: &str = "max_statements";
const DEFAULT_MAX_STATEMENTS: i64 = 5;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "TooManyStatements",
    contexts: super::DEF_CONTEXTS,
    extra_defaults,
    sniff,
};

/// ref: too_many_statements.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(
        MAX_ALLOWED_STATEMENTS_KEY,
        Value::Int(DEFAULT_MAX_STATEMENTS),
    );
    m.insert(
        super::EXCLUDE_KEY,
        Value::Array(vec![Value::Str("initialize".into())]),
    );
    m
}

/// ref: too_many_statements.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let count = s.context().number_of_statements();
    if count <= s.int_value(MAX_ALLOWED_STATEMENTS_KEY) {
        return Vec::new();
    }
    vec![s.smell_warning(
        vec![s.source_line()],
        format!("has approx {count} statements"),
        vec![("count", json!(count))],
    )]
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    /// ref: spec/reek/smell_detectors/too_many_statements_spec.rb:4
    #[test]
    fn reports_the_right_values() {
        let src = "
          class Alfa
            def bravo
              charlie = 1
              delta = 2
              echo = 3
              foxtrot = 4
              golf = 5
              hotel = 6
            end
          end
        ";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "TooManyStatements");
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.lines, vec![3]);
        assert_eq!(w.message, "has approx 6 statements");
        assert_eq!(w.parameter("count"), Some(&json!(6)));
    }

    #[test]
    fn honours_max_statements_and_the_default_exclude() {
        let src = "def initialize; a; b; c; d; e; f; end\ndef run; a; b; end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
        let found = smells_with(&DETECTOR, src, &opts(&[("max_statements", Value::Int(1))]));
        assert_eq!(
            found.iter().map(|w| w.context.as_str()).collect::<Vec<_>>(),
            ["run"]
        );
    }
}
