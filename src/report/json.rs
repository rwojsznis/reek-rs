//! The JSON report: an array of warnings, with no trailing newline.
//!
//! ref: report/json_report.rb (`print JSON.generate(smells.map(&:yaml_hash))`)

use super::{Examined, smells};

/// ref: json_report.rb#show
pub fn render(examined: &[Examined]) -> String {
    let objects: Vec<String> = smells(examined)
        .map(|warning| {
            let fields: Vec<String> = warning
                .yaml_hash()
                .iter()
                .map(|(key, value)| format!("{}:{}", quote(key), value))
                .collect();
            format!("{{{}}}", fields.join(","))
        })
        .collect();
    format!("[{}]", objects.join(","))
}

/// A JSON string. serde_json escapes the same characters Ruby's generator
/// does: `"`, `\` and the C0 controls.
fn quote(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::simple_smells;

    #[test]
    fn prints_an_empty_array_for_no_smells() {
        // ref: spec/reek/report/json_report_spec.rb:21
        assert_eq!(render(&[Examined::new("string", vec![])]), "[]");
    }

    #[test]
    fn prints_smells_in_the_gems_key_order() {
        // ref: spec/reek/report/json_report_spec.rb:28
        let out = render(&[Examined::new("string", simple_smells())]);
        assert_eq!(
            out,
            r#"[{"context":"simple","lines":[1],"message":"has the parameter name 'a'","smell_type":"UncommunicativeParameterName","source":"string","name":"a","documentation_link":"https://github.com/troessner/reek/blob/v6.6.0/docs/Uncommunicative-Parameter-Name.md"},{"context":"simple","lines":[1],"message":"doesn't depend on instance state (maybe move it to another class?)","smell_type":"UtilityFunction","source":"string","documentation_link":"https://github.com/troessner/reek/blob/v6.6.0/docs/Utility-Function.md"}]"#
        );
    }

    #[test]
    fn escapes_like_ruby() {
        let mut w = simple_smells().remove(0);
        w.message = "calls \"a\\b\"\n\u{1}".into();
        let out = render(&[Examined::new("string", vec![w])]);
        assert!(
            out.contains(r#""message":"calls \"a\\b\"\n\u0001""#),
            "{out}"
        );
    }
}
