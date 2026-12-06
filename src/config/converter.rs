//! Strings written as `"/.../"` under `accept`, `reject` and `exclude`
//! become regexps.
//!
//! ref: lib/reek/configuration/configuration_converter.rb

use super::value::{Map, Pattern, Value};
use super::{DETECTORS_KEY, DIRECTORIES_KEY};

/// ref: configuration_converter.rb REGEXABLE_ATTRIBUTES
const REGEXABLE_ATTRIBUTES: &[&str] = &["accept", "reject", "exclude"];

/// The configuration with every marked string in the `detectors` and
/// `directories` sections turned into a `Value::Regex`.
///
/// ref: configuration_converter.rb#convert
///
/// # Errors
///
/// A marked string the `regex` crate cannot compile (accepted diff 2), as
/// `"\n[/path] ..."`. The gem raises a RegexpError there.
pub(crate) fn convert(configuration: &Map) -> Result<Map, String> {
    configuration
        .iter()
        .map(|(key, value)| {
            let value = match (key.as_str(), value) {
                // ref: #strings_to_regexes_for_detectors
                (DETECTORS_KEY, Value::Map(detectors)) => {
                    Value::Map(convert_detectors(detectors, &[key])?)
                }
                // ref: #strings_to_regexes_for_directories
                (DIRECTORIES_KEY, Value::Map(directories)) => Value::Map(
                    directories
                        .iter()
                        .map(|(dir, detectors)| {
                            let detectors = match detectors {
                                Value::Map(d) => Value::Map(convert_detectors(d, &[key, dir])?),
                                other => other.clone(),
                            };
                            Ok((dir.clone(), detectors))
                        })
                        .collect::<Result<Map, String>>()?,
                ),
                (_, other) => other.clone(),
            };
            Ok((key.clone(), value))
        })
        .collect()
}

fn convert_detectors(detectors: &Map, path: &[&str]) -> Result<Map, String> {
    detectors
        .iter()
        .map(|(detector, options)| {
            let Value::Map(options) = options else {
                return Ok((detector.clone(), options.clone()));
            };
            let options = options
                .iter()
                .map(|(attribute, value)| {
                    let value = match value {
                        Value::Array(items) if REGEXABLE_ATTRIBUTES.contains(&attribute.as_str()) => {
                            Value::Array(
                                items
                                    .iter()
                                    .enumerate()
                                    .map(|(index, item)| {
                                        to_regex(item).map_err(|error| {
                                            let mut at = path.to_vec();
                                            let index = index.to_string();
                                            at.extend([detector.as_str(), attribute.as_str(), &index]);
                                            format!(
                                                "\n[/{}] is not a valid regular expression: {error}",
                                                at.join("/")
                                            )
                                        })
                                    })
                                    .collect::<Result<_, _>>()?,
                            )
                        }
                        other => other.clone(),
                    };
                    Ok((attribute.clone(), value))
                })
                .collect::<Result<Map, String>>()?;
            Ok((detector.clone(), Value::Map(options)))
        })
        .collect()
}

/// ref: configuration_converter.rb#marked_as_regex?
fn marked_as_regex(value: &str) -> bool {
    value.starts_with('/') && value.ends_with('/')
}

/// `Regexp.new(value[1..-2])` for a marked string; anything else as it is.
///
/// ref: configuration_converter.rb#to_regex
fn to_regex(item: &Value) -> Result<Value, String> {
    match item {
        Value::Str(text) if marked_as_regex(text) => {
            // `"/"[1..-2]` is `""` in Ruby.
            let source = text.get(1..text.len() - 1).unwrap_or("");
            Pattern::new(source).map(Value::Regex)
        }
        other => Ok(other.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::yaml;

    fn load(src: &str) -> Map {
        match yaml::load(src, yaml::FILE).unwrap() {
            Value::Map(m) => m,
            other => panic!("{other:?}"),
        }
    }

    fn re(source: &str) -> Value {
        Value::Regex(Pattern::new(source).unwrap())
    }

    fn s(text: &str) -> Value {
        Value::Str(text.to_string())
    }

    fn options(config: &Map, path: &[&str]) -> Map {
        let mut map = config.clone();
        for key in path {
            map = map.get(key).and_then(Value::as_map).unwrap().clone();
        }
        map
    }

    fn option(config: &Map, path: &[&str], key: &str) -> Value {
        options(config, path).get(key).unwrap().clone()
    }

    /// ref: samples/configuration/accepts_rejects_and_excludes_for_detectors.reek.yml
    const DETECTORS: &str = r#"---
detectors:
  UnusedPrivateMethod:
    exclude:
      - "/exclude regexp/"
  UncommunicativeMethodName:
    reject:
      - "reject name"
    accept:
      - "accept name"
  UncommunicativeModuleName:
    reject:
      - "reject name 1"
      - "reject name 2"
    accept:
      - "accept name 1"
      - "accept name 2"
  UncommunicativeParameterName:
    reject:
      - "reject name"
      - "/reject regexp/"
    accept:
      - "accept name"
      - "/accept regexp/"
  UncommunicativeVariableName:
    reject:
      - "/^reject regexp$/"
    accept:
      - "/accept(.*)regexp/"
"#;

    fn check_converted(config: &Map, at: &[&str]) {
        let path = |detector: &'static str| -> Vec<&str> {
            let mut p = at.to_vec();
            p.push(detector);
            p
        };
        // converts marked strings to regexes
        assert_eq!(
            option(config, &path("UnusedPrivateMethod"), "exclude"),
            Value::Array(vec![re("exclude regexp")])
        );
        // leaves regular single strings untouched
        assert_eq!(
            options(config, &path("UncommunicativeMethodName")),
            load("reject: ['reject name']\naccept: ['accept name']")
        );
        // leaves regular multiple strings untouched
        assert_eq!(
            option(config, &path("UncommunicativeModuleName"), "accept"),
            Value::Array(vec![s("accept name 1"), s("accept name 2")])
        );
        // allows mixing of regular strings and marked strings
        assert_eq!(
            option(config, &path("UncommunicativeParameterName"), "reject"),
            Value::Array(vec![s("reject name"), re("reject regexp")])
        );
        assert_eq!(
            option(config, &path("UncommunicativeParameterName"), "accept"),
            Value::Array(vec![s("accept name"), re("accept regexp")])
        );
        // converts more complex marked strings correctly to regexes
        assert_eq!(
            option(config, &path("UncommunicativeVariableName"), "reject"),
            Value::Array(vec![re("^reject regexp$")])
        );
        assert_eq!(
            option(config, &path("UncommunicativeVariableName"), "accept"),
            Value::Array(vec![re("accept(.*)regexp")])
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:132
    #[test]
    fn converts_marked_strings_for_top_level_detectors() {
        let config = convert(&load(DETECTORS)).unwrap();
        check_converted(&config, &["detectors"]);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:174
    #[test]
    fn converts_marked_strings_for_directory_directives() {
        let src = DETECTORS
            .replace("\n  ", "\n      ")
            .replace("detectors:\n", "directories:\n  \"app/controllers\":\n")
            .replace("\n      Un", "\n    Un");
        let config = convert(&load(&src)).unwrap();
        check_converted(&config, &["directories", "app/controllers"]);
    }

    #[test]
    fn leaves_other_options_alone() {
        let config = convert(&load(
            "detectors:\n  DuplicateMethodCall:\n    allow_calls: ['/puts/']\nexclude_paths: ['/tmp/']\n",
        ))
        .unwrap();
        assert_eq!(
            option(
                &config,
                &["detectors", "DuplicateMethodCall"],
                "allow_calls"
            ),
            Value::Array(vec![s("/puts/")])
        );
        assert_eq!(
            config.get("exclude_paths"),
            Some(&Value::Array(vec![s("/tmp/")]))
        );
    }

    #[test]
    fn a_lone_slash_is_the_empty_regexp() {
        let config = convert(&load(
            "detectors:\n  FeatureEnvy:\n    exclude: ['/', '//']\n",
        ))
        .unwrap();
        assert_eq!(
            option(&config, &["detectors", "FeatureEnvy"], "exclude"),
            Value::Array(vec![re(""), re("")])
        );
    }

    /// Accepted diff 2: the gem raises a RegexpError.
    #[test]
    fn a_pattern_that_does_not_compile_is_an_error() {
        let err =
            convert(&load("detectors:\n  FeatureEnvy:\n    exclude: ['/a(/']\n")).unwrap_err();
        assert!(
            err.starts_with(
                "\n[/detectors/FeatureEnvy/exclude/0] is not a valid regular expression: "
            ),
            "{err}"
        );
        let err = convert(&load(
            "directories:\n  lib:\n    FeatureEnvy:\n      exclude: [ok, '/(?<=a)b/']\n",
        ))
        .unwrap_err();
        assert!(
            err.starts_with("\n[/directories/lib/FeatureEnvy/exclude/1] "),
            "{err}"
        );
    }

    #[test]
    fn marks_strings_that_start_and_end_with_a_slash() {
        assert!(marked_as_regex("/a/"));
        assert!(marked_as_regex("/"));
        assert!(!marked_as_regex("a/"));
        assert!(!marked_as_regex("/a"));
    }
}
