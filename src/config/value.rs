//! A detector option, as the gem holds it after reading YAML: a Ruby Hash of
//! Strings, Integers, booleans, Arrays and Regexps.
//!
//! ref: lib/reek/smell_configuration.rb, lib/reek/configuration/configuration_converter.rb
//!
//! Both sources of detector options produce these values: `.reek.yml` (where a
//! `"/.../"` string under `accept`, `reject` or `exclude` becomes a `Regex`)
//! and source comments such as `# :reek:DuplicateMethodCall { max_calls: 3 }`
//! (where `!ruby/regexp /.../` does).

use regex::Regex;

/// A detector option value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Regex(Pattern),
    Array(Vec<Value>),
    Map(Map),
}

impl Value {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&Map> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    /// Whether a String or Regexp matches `text` as the gem's
    /// `CodeContext#matches?` does: a String is quoted and so matches as a
    /// substring, a Regexp is searched for anywhere in the text.
    ///
    /// ref: lib/reek/context/code_context.rb#matches?
    pub fn matches(&self, text: &str) -> bool {
        match self {
            Value::Str(s) => text.contains(s.as_str()),
            Value::Regex(p) => p.is_match(text),
            _ => false,
        }
    }

    /// Whether any String or Regexp in an Array value matches `text`.
    pub fn any_matches(&self, text: &str) -> bool {
        self.as_array()
            .is_some_and(|items| items.iter().any(|v| v.matches(text)))
    }
}

/// A compiled pattern that remembers its source, so it can compare equal
/// and be printed back as `/source/`.
#[derive(Debug, Clone)]
pub struct Pattern {
    source: String,
    regex: Regex,
}

impl Pattern {
    /// Compiles a pattern written in Ruby syntax, without its slashes.
    ///
    /// # Errors
    ///
    /// Returns the regex crate's message when the pattern does not compile.
    /// See `docs/accepted-diffs.md` for the Ruby features it lacks.
    pub fn new(source: &str) -> Result<Pattern, String> {
        let regex = Regex::new(source).map_err(|e| e.to_string())?;
        Ok(Pattern {
            source: source.to_string(),
            regex,
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text)
    }

    pub fn regex(&self) -> &Regex {
        &self.regex
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

/// An insertion-ordered String-keyed map: Ruby's Hash.
///
/// Order matters: the gem walks `overrides` in the order the YAML gives them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map(Vec<(String, Value)>);

impl Map {
    pub fn new() -> Map {
        Map(Vec::new())
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Sets `key`, keeping its position if it is already there, as
    /// `Hash#[]=` does.
    pub fn insert(&mut self, key: impl Into<String>, value: Value) {
        let key = key.into();
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.0.push((key, value));
        }
    }

    /// `Hash#merge`: `other` wins, new keys go at the end.
    #[must_use]
    pub fn merged(&self, other: &Map) -> Map {
        let mut out = self.clone();
        for (k, v) in other.iter() {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    pub fn iter(&self) -> impl Iterator<Item = &(String, Value)> {
        self.0.iter()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(k, _)| k.as_str())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<(String, Value)> for Map {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(iter: I) -> Self {
        let mut map = Map::new();
        for (k, v) in iter {
            map.insert(k, v);
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_match_as_substrings_and_regexes_search() {
        assert!(Value::Str("init".into()).matches("Foo#initialize"));
        assert!(!Value::Str("^Foo".into()).matches("Foo#bar"));
        assert!(Value::Regex(Pattern::new("^Foo#").unwrap()).matches("Foo#bar"));
        assert!(!Value::Regex(Pattern::new("^Bar").unwrap()).matches("Foo#bar"));
    }

    #[test]
    fn merge_keeps_order_and_lets_the_right_side_win() {
        let a: Map = [("x".into(), Value::Int(1)), ("y".into(), Value::Int(2))]
            .into_iter()
            .collect();
        let b: Map = [("y".into(), Value::Int(3)), ("z".into(), Value::Int(4))]
            .into_iter()
            .collect();
        let m = a.merged(&b);
        assert_eq!(m.keys().collect::<Vec<_>>(), ["x", "y", "z"]);
        assert_eq!(m.get("y"), Some(&Value::Int(3)));
    }
}
