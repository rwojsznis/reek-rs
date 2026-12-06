//! The YAML report: a sequence of warnings.
//!
//! ref: report/yaml_report.rb (`print smells.map(&:yaml_hash).to_yaml`)

use super::yaml_emitter::{Node, dump};
use super::{Examined, smells};
use serde_json::Value as Json;

/// ref: yaml_report.rb#show
pub fn render(examined: &[Examined]) -> String {
    let warnings = smells(examined)
        .map(|warning| {
            Node::Map(
                warning
                    .yaml_hash()
                    .into_iter()
                    .map(|(key, value)| (key, node(&value)))
                    .collect(),
            )
        })
        .collect();
    dump(&Node::Seq(warnings))
}

/// A warning parameter as a YAML node.
fn node(value: &Json) -> Node {
    match value {
        Json::Null => Node::Null,
        Json::Bool(b) => Node::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Node::Int(i),
            None => Node::Str(n.to_string()),
        },
        Json::String(s) => Node::Str(s.clone()),
        Json::Array(items) => Node::Seq(items.iter().map(node).collect()),
        Json::Object(map) => Node::Map(map.iter().map(|(k, v)| (k.clone(), node(v))).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::simple_smells;
    use serde_json::json;

    #[test]
    fn prints_an_empty_sequence_for_no_smells() {
        // ref: spec/reek/report/yaml_report_spec.rb:21
        assert_eq!(render(&[Examined::new("string", vec![])]), "--- []\n");
    }

    #[test]
    fn prints_smells_in_the_gems_key_order() {
        // ref: spec/reek/report/yaml_report_spec.rb:28
        assert_eq!(
            render(&[Examined::new("string", simple_smells())]),
            "---\n\
             - context: simple\n\
             \x20 lines:\n\
             \x20 - 1\n\
             \x20 message: has the parameter name 'a'\n\
             \x20 smell_type: UncommunicativeParameterName\n\
             \x20 source: string\n\
             \x20 name: a\n\
             \x20 documentation_link: https://github.com/troessner/reek/blob/v6.6.0/docs/Uncommunicative-Parameter-Name.md\n\
             - context: simple\n\
             \x20 lines:\n\
             \x20 - 1\n\
             \x20 message: doesn't depend on instance state (maybe move it to another class?)\n\
             \x20 smell_type: UtilityFunction\n\
             \x20 source: string\n\
             \x20 documentation_link: https://github.com/troessner/reek/blob/v6.6.0/docs/Utility-Function.md\n"
        );
    }

    #[test]
    fn list_parameters_and_counts() {
        let mut w = simple_smells().remove(0);
        w.smell_type = "DataClump".into();
        w.lines = vec![2, 5];
        w.parameters = vec![
            ("parameters".into(), json!(["a", "y"])),
            ("count".into(), json!(2)),
        ];
        let out = render(&[Examined::new("string", vec![w])]);
        assert!(out.contains("  lines:\n  - 2\n  - 5\n"), "{out}");
        assert!(
            out.contains("  parameters:\n  - a\n  - \"y\"\n  count: 2\n"),
            "{out}"
        );
    }
}
