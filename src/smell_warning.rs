//! One smell found in one place.
//!
//! ref: lib/reek/smell_warning.rb

use serde_json::Value as Json;
use std::cmp::Ordering;

/// The reek release whose documentation the warnings link to. The smells are
/// the gem's, so its docs explain them; see `docs/design-notes.md`.
pub const REEK_DOCS_VERSION: &str = "6.6.0";

/// A smell warning.
///
/// Ordering and equality use only the smell type, context, message and
/// lines, as the gem's `identifying_values` do: `Examiner#smells` sorts and
/// de-duplicates on them.
#[derive(Debug, Clone)]
pub struct SmellWarning {
    pub smell_type: String,
    pub source: String,
    pub context: String,
    pub lines: Vec<u32>,
    pub message: String,
    /// Detector-specific values, in the order the detector adds them. The
    /// reports print them after the base keys.
    pub parameters: Vec<(String, Json)>,
}

impl SmellWarning {
    /// `"SmellType: Context message"`. ref: smell_warning.rb#base_message
    pub fn base_message(&self) -> String {
        format!("{}: {} {}", self.smell_type, self.context, self.message)
    }

    /// ref: smell_warning.rb#explanatory_link
    pub fn explanatory_link(&self) -> String {
        documentation_link(&self.smell_type)
    }

    /// A parameter by name.
    pub fn parameter(&self, name: &str) -> Option<&Json> {
        self.parameters
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }

    /// The warning's keys and values in the gem's order: the base keys, then
    /// the detector's parameters. A parameter named like a base key replaces
    /// it in place, as `Hash#merge` does.
    ///
    /// ref: smell_warning.rb#to_hash
    pub fn to_hash(&self) -> Vec<(String, Json)> {
        let mut entries: Vec<(String, Json)> = vec![
            ("context".into(), Json::from(self.context.clone())),
            ("lines".into(), Json::from(self.lines.clone())),
            ("message".into(), Json::from(self.message.clone())),
            ("smell_type".into(), Json::from(self.smell_type.clone())),
            ("source".into(), Json::from(self.source.clone())),
        ];
        for (key, value) in &self.parameters {
            merge_entry(&mut entries, key.clone(), value.clone());
        }
        entries
    }

    /// `to_hash` plus `documentation_link`, as the JSON and YAML reports
    /// print it. ref: smell_warning.rb#yaml_hash
    pub fn yaml_hash(&self) -> Vec<(String, Json)> {
        let mut entries = self.to_hash();
        merge_entry(
            &mut entries,
            "documentation_link".into(),
            Json::from(self.explanatory_link()),
        );
        entries
    }

    fn identifying_values(&self) -> (&str, &str, &str, &[u32]) {
        (&self.smell_type, &self.context, &self.message, &self.lines)
    }
}

impl PartialEq for SmellWarning {
    fn eq(&self, other: &Self) -> bool {
        self.identifying_values() == other.identifying_values()
    }
}

impl Eq for SmellWarning {}

impl PartialOrd for SmellWarning {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SmellWarning {
    fn cmp(&self, other: &Self) -> Ordering {
        self.identifying_values().cmp(&other.identifying_values())
    }
}

/// `Hash#[]=` on an ordered list of entries.
fn merge_entry(entries: &mut Vec<(String, Json)>, key: String, value: Json) {
    match entries.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = value,
        None => entries.push((key, value)),
    }
}

/// The docs URL for a smell type or a docs page title.
///
/// ref: lib/reek/documentation_link.rb
pub fn documentation_link(subject: &str) -> String {
    format!(
        "https://github.com/troessner/reek/blob/v{REEK_DOCS_VERSION}/docs/{}.md",
        name_to_param(subject)
    )
}

/// `"DuplicateMethodCall"` → `"Duplicate-Method-Call"`,
/// `"Smell Suppression"` → `"Smell-Suppression"`.
///
/// ref: documentation_link.rb#name_to_param, which splits on
/// `/([A-Z][a-z][a-z]*)/` and keeps the captures.
fn name_to_param(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut parts: Vec<String> = Vec::new();
    let mut rest = String::new();
    let mut i = 0;
    while i < chars.len() {
        let is_word = chars[i].is_ascii_uppercase()
            && chars.get(i + 1).is_some_and(char::is_ascii_lowercase)
            && chars.get(i + 2).is_some_and(char::is_ascii_lowercase);
        if is_word {
            parts.push(std::mem::take(&mut rest));
            let mut word = String::new();
            word.push(chars[i]);
            i += 1;
            while i < chars.len() && chars[i].is_ascii_lowercase() {
                word.push(chars[i]);
                i += 1;
            }
            parts.push(word);
        } else {
            rest.push(chars[i]);
            i += 1;
        }
    }
    parts.push(rest);
    parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_split_camel_case_like_the_gem() {
        assert_eq!(
            documentation_link("DuplicateMethodCall"),
            "https://github.com/troessner/reek/blob/v6.6.0/docs/Duplicate-Method-Call.md"
        );
        assert_eq!(name_to_param("Smell Suppression"), "Smell-Suppression");
        assert_eq!(name_to_param("Code Smells"), "Code-Smells");
        assert_eq!(name_to_param("NilCheck"), "Nil-Check");
    }

    #[test]
    fn hashes_keep_the_gems_key_order() {
        let w = SmellWarning {
            smell_type: "DataClump".into(),
            source: "a.rb".into(),
            context: "Foo".into(),
            lines: vec![1, 2],
            message: "takes parameters [a, b] to 2 methods".into(),
            parameters: vec![
                ("parameters".into(), serde_json::json!(["a", "b"])),
                ("source".into(), serde_json::json!("override")),
            ],
        };
        let keys: Vec<String> = w.yaml_hash().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            [
                "context",
                "lines",
                "message",
                "smell_type",
                "source",
                "parameters",
                "documentation_link"
            ]
        );
        assert_eq!(w.to_hash()[4].1, serde_json::json!("override"));
        assert_eq!(
            w.base_message(),
            "DataClump: Foo takes parameters [a, b] to 2 methods"
        );
        assert_eq!(
            w.parameter("parameters"),
            Some(&serde_json::json!(["a", "b"]))
        );
    }

    #[test]
    fn ordering_uses_identifying_values_only() {
        let w = |src: &str, line: u32| SmellWarning {
            smell_type: "NilCheck".into(),
            source: src.into(),
            context: "Foo#bar".into(),
            lines: vec![line],
            message: "performs a nil-check".into(),
            parameters: vec![],
        };
        assert_eq!(w("a.rb", 1), w("b.rb", 1));
        assert!(w("a.rb", 1) < w("a.rb", 2));
    }
}
