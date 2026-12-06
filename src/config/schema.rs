//! The `.reek.yml` schema and its validation.
//!
//! ref: lib/reek/configuration/schema.rb, schema_validator.rb
//!
//! The gem validates with dry-schema (`Dry::Schema.Params`, `validate_keys`).
//! This is that schema written out by hand, with the parts of dry-schema's
//! behaviour a user can see:
//!
//! * Unknown keys are reported first, in document order, at the deepest path
//!   (`[/detectors/DoesNotExist/enabled] is not allowed.`).
//! * Then the value rules, in schema order. A top-level key with an unknown
//!   key under it gets no value errors, as dry-schema skips its rule.
//! * Values are checked after Params coercion: `enabled: "yes"`, `enabled: 1`
//!   and `max_statements: "8"` pass, and `""` is an empty list.

use super::value::{Map, Value};
use super::{DETECTORS_KEY, DIRECTORIES_KEY, EXCLUDE_PATHS_KEY};
use crate::detectors::{ENABLED_KEY, EXCLUDE_KEY, OVERRIDES_KEY};

/// The whole message for an error dry-schema does not catch, such as
/// `detectors: 3`. ref: schema_validator.rb#validate (`rescue NoMethodError`)
pub(crate) const UNRECOGNIZED: &str = "unrecognized configuration data";

/// Checks a parsed `.reek.yml` against the schema.
///
/// # Errors
///
/// The validator's message: `"\n[/path] text."` per problem, or
/// [`UNRECOGNIZED`].
pub(crate) fn validate(config: &Value) -> Result<(), String> {
    let Value::Map(config) = config else {
        return Err(UNRECOGNIZED.to_string());
    };
    // The gem builds the `directories` rules from the directory names, and
    // fails with a Ruby NoMethodError when there is no Hash to take them from.
    let directories: Vec<String> = match config.get(DIRECTORIES_KEY) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Map(dirs)) => dirs.keys().map(str::to_string).collect(),
        Some(_) => return Err(format!("\n{}", at(&[DIRECTORIES_KEY], "must be a hash"))),
    };
    let mut unknown = Vec::new();
    check_map_keys(
        Some(Node::Root(&directories)),
        config,
        &mut Vec::new(),
        &mut unknown,
    );
    let skipped: Vec<&str> = unknown
        .iter()
        .filter_map(|path| path.first().map(String::as_str))
        .collect();
    let errors = rules(config, &skipped).map_err(|Unrecognized| UNRECOGNIZED.to_string())?;
    let lines: Vec<String> = unknown
        .iter()
        .map(|path| at(path, "is not allowed"))
        .chain(errors)
        .collect();
    if lines.is_empty() {
        Ok(())
    } else {
        Err(format!("\n{}", lines.join("\n")))
    }
}

/// The values the schema accepts, as the types it accepts them as: what
/// dry-schema's Params coercion would give. `enabled: "no"` is `false`,
/// `max_statements: "8"` is 8, `exclude: ""` is `[]`. Call it on a
/// configuration that [`validate`] accepted.
///
/// The gem validates the coerced values but goes on with the raw ones; see
/// `docs/accepted-diffs.md`.
pub(crate) fn coerce(config: &Map) -> Map {
    config
        .iter()
        .map(|(key, value)| {
            let value = match (key.as_str(), value) {
                (DETECTORS_KEY, Value::Map(detectors)) => Value::Map(coerce_detectors(detectors)),
                (DIRECTORIES_KEY, Value::Map(dirs)) => Value::Map(
                    dirs.iter()
                        .map(|(dir, detectors)| {
                            let detectors = match detectors {
                                Value::Map(d) => Value::Map(coerce_detectors(d)),
                                other => other.clone(),
                            };
                            (dir.clone(), detectors)
                        })
                        .collect(),
                ),
                (EXCLUDE_PATHS_KEY, paths) => coerce_value(Kind::Strings, paths),
                (_, other) => other.clone(),
            };
            (key.clone(), value)
        })
        .collect()
}

/// What a detector option holds. ref: schema.rb
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `filled(:bool)`
    Bool,
    /// `filled(:integer)`
    Int,
    /// `array(:string)`
    Strings,
    /// `array(:string) & filled?`
    FilledStrings,
    /// LongParameterList's `{ initialize: { max_params: Integer } }`.
    Overrides,
}

const NAMES: &[(&str, Kind)] = &[("reject", Kind::Strings), ("accept", Kind::Strings)];

/// Each detector's options beyond `enabled` and `exclude`, in the schema's
/// order. ref: schema.rb ALL_DETECTORS_SCHEMA
static DETECTORS: &[(&str, &[(&str, Kind)])] = &[
    ("Attribute", &[]),
    ("BooleanParameter", &[]),
    ("ClassVariable", &[]),
    ("ControlParameter", &[]),
    (
        "DataClump",
        &[("max_copies", Kind::Int), ("min_clump_size", Kind::Int)],
    ),
    (
        "DuplicateMethodCall",
        &[("max_calls", Kind::Int), ("allow_calls", Kind::Strings)],
    ),
    ("FeatureEnvy", &[]),
    ("InstanceVariableAssumption", &[]),
    ("IrresponsibleModule", &[]),
    (
        "LongParameterList",
        &[("max_params", Kind::Int), (OVERRIDES_KEY, Kind::Overrides)],
    ),
    ("LongYieldList", &[("max_params", Kind::Int)]),
    ("ManualDispatch", &[]),
    ("MissingSafeMethod", &[]),
    ("ModuleInitialize", &[]),
    (
        "NestedIterators",
        &[
            ("max_allowed_nesting", Kind::Int),
            ("ignore_iterators", Kind::FilledStrings),
        ],
    ),
    ("NilCheck", &[]),
    ("RepeatedConditional", &[("max_ifs", Kind::Int)]),
    ("SubclassedFromCoreClass", &[]),
    ("TooManyConstants", &[("max_constants", Kind::Int)]),
    (
        "TooManyInstanceVariables",
        &[("max_instance_variables", Kind::Int)],
    ),
    ("TooManyMethods", &[("max_methods", Kind::Int)]),
    ("TooManyStatements", &[("max_statements", Kind::Int)]),
    ("UncommunicativeMethodName", NAMES),
    ("UncommunicativeModuleName", NAMES),
    ("UncommunicativeParameterName", NAMES),
    ("UncommunicativeVariableName", NAMES),
    ("UnusedParameters", &[]),
    ("UnusedPrivateMethod", &[]),
    ("UtilityFunction", &[("public_methods_only", Kind::Bool)]),
];

const INITIALIZE: &str = "initialize";
const MAX_PARAMS: &str = "max_params";

/// All of a detector's options, in the schema's order.
fn options(detector: &str) -> Option<Vec<(&'static str, Kind)>> {
    let (_, extra) = DETECTORS.iter().find(|(name, _)| *name == detector)?;
    let mut all = vec![(ENABLED_KEY, Kind::Bool), (EXCLUDE_KEY, Kind::Strings)];
    all.extend_from_slice(extra);
    Some(all)
}

/// A place in the schema, for finding unknown keys.
#[derive(Debug, Clone, Copy)]
enum Node<'a> {
    Root(&'a [String]),
    Detectors,
    Directories(&'a [String]),
    Detector(&'static str),
    Overrides,
    Initialize,
    /// A scalar or a list of strings: no keys below.
    Value,
}

impl<'a> Node<'a> {
    fn child(self, key: &str) -> Option<Node<'a>> {
        match self {
            Node::Root(directories) => match key {
                DETECTORS_KEY => Some(Node::Detectors),
                DIRECTORIES_KEY => Some(Node::Directories(directories)),
                EXCLUDE_PATHS_KEY => Some(Node::Value),
                _ => None,
            },
            Node::Detectors => DETECTORS
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(name, _)| Node::Detector(name)),
            Node::Directories(directories) => directories
                .iter()
                .any(|d| d == key)
                .then_some(Node::Detectors),
            Node::Detector(name) => {
                let (_, kind) = options(name)?
                    .into_iter()
                    .find(|(option, _)| *option == key)?;
                Some(if kind == Kind::Overrides {
                    Node::Overrides
                } else {
                    Node::Value
                })
            }
            Node::Overrides => (key == INITIALIZE).then_some(Node::Initialize),
            Node::Initialize => (key == MAX_PARAMS).then_some(Node::Value),
            Node::Value => None,
        }
    }

    /// Whether a value with no keys may stand here. `directories` with no
    /// directory has no key paths below it, so dry-schema calls it unknown.
    fn takes_a_value(self) -> bool {
        !matches!(self, Node::Directories([]))
    }
}

/// Collects the paths of unknown keys, as dry-schema's `KeyValidator` does:
/// every path from the root to a leaf of the input that the schema does not
/// have.
///
/// ref: dry-schema key_validator.rb#call, #key_paths
fn check_keys(
    node: Option<Node<'_>>,
    value: &Value,
    path: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    match value {
        Value::Map(map) if !map.is_empty() => check_map_keys(node, map, path, out),
        // No list in the schema holds hashes, so every path into one is
        // unknown.
        Value::Array(items) if items.iter().any(is_filled_container) => {
            unknown_in_array(items, path, out);
        }
        _ => {
            if !node.is_some_and(Node::takes_a_value) {
                out.push(path.clone());
            }
        }
    }
}

fn check_map_keys(
    node: Option<Node<'_>>,
    map: &Map,
    path: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    for (key, value) in map.iter() {
        path.push(key.clone());
        check_keys(node.and_then(|n| n.child(key)), value, path, out);
        path.pop();
    }
}

/// ref: dry-schema key_validator.rb#traverse_array
fn unknown_in_array(items: &[Value], path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    for (index, item) in items.iter().enumerate() {
        path.push(index.to_string());
        match item {
            Value::Map(map) => check_map_keys(None, map, path, out),
            Value::Array(inner) => unknown_in_array(inner, path, out),
            _ => {}
        }
        path.pop();
    }
}

fn is_filled_container(value: &Value) -> bool {
    match value {
        Value::Map(map) => !map.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => false,
    }
}

/// A value dry-schema's `filled?` accepts: not nil, not an empty String,
/// Array or Hash.
fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Str(s) => !s.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Map(map) => !map.is_empty(),
        _ => true,
    }
}

/// A value the validator cannot handle at all; the gem rescues the
/// NoMethodError and says [`UNRECOGNIZED`].
struct Unrecognized;

/// The value rules of the top-level keys that have no unknown keys below
/// them, in schema order.
///
/// ref: schema.rb.schema
fn rules(config: &Map, skipped: &[&str]) -> Result<Vec<String>, Unrecognized> {
    let mut errors = Vec::new();
    let checked = |key: &str| config.get(key).filter(|_| !skipped.contains(&key));
    if let Some(detectors) = checked(DETECTORS_KEY) {
        check_detectors(detectors, &[DETECTORS_KEY.to_string()], &mut errors)?;
    }
    if let Some(Value::Map(directories)) = checked(DIRECTORIES_KEY) {
        for (dir, detectors) in directories.iter() {
            check_detectors(
                detectors,
                &[DIRECTORIES_KEY.to_string(), dir.clone()],
                &mut errors,
            )?;
        }
    }
    if let Some(paths) = checked(EXCLUDE_PATHS_KEY) {
        check_strings(paths, &[EXCLUDE_PATHS_KEY.to_string()], false, &mut errors);
    }
    Ok(errors)
}

/// `filled(ALL_DETECTORS_SCHEMA)`
fn check_detectors(
    value: &Value,
    path: &[String],
    errors: &mut Vec<String>,
) -> Result<(), Unrecognized> {
    if !filled(value) {
        errors.push(at(path, "must be filled"));
        return Ok(());
    }
    let Value::Map(detectors) = value else {
        return Err(Unrecognized);
    };
    for (name, _) in DETECTORS {
        if let Some(options) = detectors.get(name) {
            check_detector(name, options, &join(path, name), errors);
        }
    }
    Ok(())
}

/// `optional(:Name).filled(:hash) do ... end`
fn check_detector(name: &str, value: &Value, path: &[String], errors: &mut Vec<String>) {
    check_hash(value, path, errors, |given, errors| {
        for (key, kind) in options(name).unwrap_or_default() {
            if let Some(value) = given.get(key) {
                check_value(kind, value, &join(path, key), errors);
            }
        }
    });
}

fn check_value(kind: Kind, value: &Value, path: &[String], errors: &mut Vec<String>) {
    match kind {
        Kind::Bool => {
            if !filled(value) {
                errors.push(at(path, "must be filled"));
            } else if to_bool(value).is_none() {
                errors.push(at(path, "must be boolean"));
            }
        }
        Kind::Int => {
            if !filled(value) {
                errors.push(at(path, "must be filled"));
            } else if to_int(value).is_none() {
                errors.push(at(path, "must be an integer"));
            }
        }
        Kind::Strings => check_strings(value, path, false, errors),
        Kind::FilledStrings => check_strings(value, path, true, errors),
        Kind::Overrides => check_hash(value, path, errors, |overrides, errors| {
            check_required(
                overrides,
                INITIALIZE,
                path,
                errors,
                |initialize, path, errors| {
                    check_hash(initialize, path, errors, |initialize, errors| {
                        check_required(
                            initialize,
                            MAX_PARAMS,
                            path,
                            errors,
                            |max, path, errors| {
                                check_value(Kind::Int, max, path, errors);
                            },
                        );
                    });
                },
            );
        }),
    }
}

/// `filled(:hash) do ... end`
fn check_hash(
    value: &Value,
    path: &[String],
    errors: &mut Vec<String>,
    members: impl FnOnce(&Map, &mut Vec<String>),
) {
    if !filled(value) {
        errors.push(at(path, "must be filled"));
    } else if let Value::Map(map) = value {
        members(map, errors);
    } else {
        errors.push(at(path, "must be a hash"));
    }
}

/// `required(:key)`
fn check_required(
    map: &Map,
    key: &str,
    path: &[String],
    errors: &mut Vec<String>,
    member: impl FnOnce(&Value, &[String], &mut Vec<String>),
) {
    let path = join(path, key);
    match map.get(key) {
        Some(value) => member(value, &path, errors),
        None => errors.push(at(&path, "is missing")),
    }
}

/// `array(:string)`, and `& filled?` when `nonempty`. Params coercion reads
/// `""` as an empty list.
fn check_strings(value: &Value, path: &[String], nonempty: bool, errors: &mut Vec<String>) {
    let items = match value {
        Value::Str(s) if s.is_empty() => &[][..],
        Value::Array(items) => items.as_slice(),
        _ => {
            errors.push(at(path, "must be an array"));
            return;
        }
    };
    if nonempty && items.is_empty() {
        errors.push(at(path, "must be filled"));
        return;
    }
    for (index, item) in items.iter().enumerate() {
        if !matches!(item, Value::Str(_)) {
            errors.push(at(&join(path, &index.to_string()), "must be a string"));
        }
    }
}

/// ref: dry-types coercions/params.rb TRUE_VALUES, FALSE_VALUES, #to_true
fn to_bool(value: &Value) -> Option<bool> {
    const TRUE: &[&str] = &[
        "1", "on", "On", "ON", "t", "true", "True", "TRUE", "T", "y", "yes", "Yes", "YES", "Y",
    ];
    const FALSE: &[&str] = &[
        "0", "off", "Off", "OFF", "f", "false", "False", "FALSE", "F", "n", "no", "No", "NO", "N",
    ];
    match value {
        Value::Bool(b) => Some(*b),
        Value::Int(1) => Some(true),
        Value::Int(0) => Some(false),
        Value::Str(s) if TRUE.contains(&s.as_str()) => Some(true),
        Value::Str(s) if FALSE.contains(&s.as_str()) => Some(false),
        _ => None,
    }
}

/// ref: dry-types coercions.rb#to_int: `Integer(input, 10)` for a String,
/// `Integer(input)` otherwise.
#[allow(clippy::cast_possible_truncation, reason = "Integer(8.5) is 8")]
fn to_int(value: &Value) -> Option<i64> {
    match value {
        Value::Int(i) => Some(*i),
        Value::Float(f) if f.is_finite() => Some(f.trunc() as i64),
        Value::Str(s) => ruby_integer(s),
        _ => None,
    }
}

/// Ruby's `Integer(string, 10)`: blanks around, a sign, an optional `0d`,
/// digits with single underscores between them.
fn ruby_integer(text: &str) -> Option<i64> {
    let text = text.trim_matches(super::yaml::is_ruby_space);
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let rest = rest
        .strip_prefix("0d")
        .or_else(|| rest.strip_prefix("0D"))
        .unwrap_or(rest);
    let well_formed = !rest.is_empty()
        && !rest.starts_with('_')
        && !rest.ends_with('_')
        && !rest.contains("__")
        && rest.chars().all(|c| c.is_ascii_digit() || c == '_');
    if !well_formed {
        return None;
    }
    let digits: String = rest.chars().filter(|c| *c != '_').collect();
    let n: i64 = digits.parse().ok()?;
    Some(if negative { -n } else { n })
}

fn coerce_detectors(detectors: &Map) -> Map {
    detectors
        .iter()
        .map(|(name, given)| {
            let given = match (options(name), given) {
                (Some(kinds), Value::Map(given)) => Value::Map(
                    given
                        .iter()
                        .map(|(key, value)| {
                            let value = kinds.iter().find(|(option, _)| option == key).map_or_else(
                                || value.clone(),
                                |(_, kind)| coerce_value(*kind, value),
                            );
                            (key.clone(), value)
                        })
                        .collect(),
                ),
                (_, other) => other.clone(),
            };
            (name.clone(), given)
        })
        .collect()
}

fn coerce_value(kind: Kind, value: &Value) -> Value {
    match (kind, value) {
        (Kind::Bool, _) => to_bool(value).map_or_else(|| value.clone(), Value::Bool),
        (Kind::Int, _) => to_int(value).map_or_else(|| value.clone(), Value::Int),
        (Kind::Strings | Kind::FilledStrings, Value::Str(s)) if s.is_empty() => {
            Value::Array(Vec::new())
        }
        (Kind::Overrides, Value::Map(overrides)) => Value::Map(
            overrides
                .iter()
                .map(|(key, value)| {
                    let value = match (key.as_str(), value) {
                        (INITIALIZE, Value::Map(initialize)) => Value::Map(
                            initialize
                                .iter()
                                .map(|(key, value)| {
                                    let value = if key == MAX_PARAMS {
                                        coerce_value(Kind::Int, value)
                                    } else {
                                        value.clone()
                                    };
                                    (key.clone(), value)
                                })
                                .collect(),
                        ),
                        _ => value.clone(),
                    };
                    (key.clone(), value)
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn join(path: &[String], key: &str) -> Vec<String> {
    let mut path = path.to_vec();
    path.push(key.to_string());
    path
}

/// One line of the message. ref: schema_validator.rb#error_message
fn at<S: AsRef<str>>(path: &[S], text: &str) -> String {
    let path: Vec<&str> = path.iter().map(AsRef::as_ref).collect();
    format!("[/{}] {text}.", path.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::yaml;

    fn check(src: &str) -> Result<(), String> {
        let config = yaml::load(src, yaml::FILE).unwrap();
        validate(&config)
    }

    fn error(src: &str) -> String {
        check(src).unwrap_err()
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:11
    #[test]
    fn a_valid_configuration_passes() {
        let src = "detectors:\n  UncommunicativeVariableName:\n    enabled: false\n  UncommunicativeMethodName:\n    enabled: false\n";
        assert_eq!(check(src), Ok(()));
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:26
    #[test]
    fn a_configuration_that_is_not_a_hash_is_unrecognized() {
        assert_eq!(error("Not a valid configuration file"), UNRECOGNIZED);
        assert_eq!(error("[1]"), UNRECOGNIZED);
        assert_eq!(error("3"), UNRECOGNIZED);
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:35
    #[test]
    fn an_unknown_detector_is_not_allowed() {
        assert_eq!(
            error("detectors:\n  DoesNotExist:\n    enabled: false\n"),
            "\n[/detectors/DoesNotExist/enabled] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  DoesNotExist: {}\n"),
            "\n[/detectors/DoesNotExist] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  BaseDetector:\n    enabled: true\n"),
            "\n[/detectors/BaseDetector/enabled] is not allowed."
        );
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:50
    #[test]
    fn enabled_must_be_boolean() {
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    enabled: 'foo'\n"),
            "\n[/detectors/FeatureEnvy/enabled] must be boolean."
        );
        for bad in ["2", "1.0", "'nil'", "[1]"] {
            assert_eq!(
                error(&format!("detectors:\n  FeatureEnvy:\n    enabled: {bad}\n")),
                "\n[/detectors/FeatureEnvy/enabled] must be boolean.",
                "{bad}"
            );
        }
        // Params coercion accepts these.
        for good in ["'yes'", "'false'", "1", "0", "'t'", "'N'", "'TRUE'", "on"] {
            assert_eq!(
                check(&format!(
                    "detectors:\n  FeatureEnvy:\n    enabled: {good}\n"
                )),
                Ok(()),
                "{good}"
            );
        }
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:65
    #[test]
    fn an_unknown_option_is_not_allowed() {
        assert_eq!(
            error("detectors:\n  DataClump:\n    does_not_exist: 42\n"),
            "\n[/detectors/DataClump/does_not_exist] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    enabled: true\n    foo: 1\n    bar: 2\n"),
            "\n[/detectors/FeatureEnvy/foo] is not allowed.\n[/detectors/FeatureEnvy/bar] is not allowed."
        );
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:80
    #[test]
    fn exclude_reject_and_accept_must_be_lists_of_strings() {
        for attribute in ["exclude", "reject", "accept"] {
            assert_eq!(
                error(&format!(
                    "detectors:\n  UncommunicativeMethodName:\n    {attribute}: 42\n"
                )),
                format!("\n[/detectors/UncommunicativeMethodName/{attribute}] must be an array.")
            );
            assert_eq!(
                error(&format!(
                    "detectors:\n  UncommunicativeMethodName:\n    {attribute}: [42, 'foo']\n"
                )),
                format!("\n[/detectors/UncommunicativeMethodName/{attribute}/0] must be a string.")
            );
        }
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:116
    #[test]
    fn exclude_paths_must_be_a_list_of_strings() {
        assert_eq!(
            error("exclude_paths: 42\n"),
            "\n[/exclude_paths] must be an array."
        );
        assert_eq!(
            error("exclude_paths: [42, 'foo']\n"),
            "\n[/exclude_paths/0] must be a string."
        );
        assert_eq!(
            error("exclude_paths: [1, foo, 2]\n"),
            "\n[/exclude_paths/0] must be a string.\n[/exclude_paths/2] must be a string."
        );
        assert_eq!(
            error("exclude_paths:\n"),
            "\n[/exclude_paths] must be an array."
        );
        assert_eq!(check("exclude_paths: []\n"), Ok(()));
        assert_eq!(check("exclude_paths: ''\n"), Ok(()));
    }

    /// ref: spec/reek/configuration/schema_validator_spec.rb:142
    #[test]
    fn checks_directory_directives() {
        assert_eq!(
            error("directories:\n  web_app/app/helpers:\n    Bar:\n      enabled: false\n"),
            "\n[/directories/web_app/app/helpers/Bar/enabled] is not allowed."
        );
        assert_eq!(
            error(
                "directories:\n  web_app/app/controllers:\n    NestedIterators:\n      foo: false\n"
            ),
            "\n[/directories/web_app/app/controllers/NestedIterators/foo] is not allowed."
        );
        assert_eq!(
            error("directories:\n  'a/b':\n    FeatureEnvy:\n      enabled: 3\n"),
            "\n[/directories/a/b/FeatureEnvy/enabled] must be boolean."
        );
        assert_eq!(error("directories:\n"), "\n[/directories] is not allowed.");
        assert_eq!(
            error("directories: {}\n"),
            "\n[/directories] is not allowed."
        );
        assert_eq!(
            error("directories:\n  foo:\n"),
            "\n[/directories/foo] must be filled."
        );
        assert_eq!(error("directories:\n  foo: 3\n"), UNRECOGNIZED);
        assert_eq!(
            error("directories: 3\n"),
            "\n[/directories] must be a hash."
        );
    }

    /// ref: features/configuration_files/schema_validation.feature:13
    #[test]
    fn detectors_directories_and_exclude_paths_mixed() {
        let src = "---
detectors:
  IrresponsibleModule:
    enabled: false
  NestedIterators:
    exclude:
      - \"MyWorker#self.class_method\"
      - \"AnotherWorker#instance_method\"
  DataClump:
    max_copies: 3
    min_clump_size: 3

directories:
  \"web_app/app/controllers\":
    NestedIterators:
      enabled: false
  \"web_app/app/helpers\":
    UtilityFunction:
      enabled: false

exclude_paths:
  - lib/legacy
";
        assert_eq!(check(src), Ok(()));
    }

    #[test]
    fn unknown_top_level_keys_are_not_allowed() {
        assert_eq!(error("foo: 1\n"), "\n[/foo] is not allowed.");
        assert_eq!(error("foo:\n  a: 1\n"), "\n[/foo/a] is not allowed.");
        // The pre-5 format, without the `detectors` level.
        assert_eq!(
            error("FeatureEnvy:\n  enabled: false\n"),
            "\n[/FeatureEnvy/enabled] is not allowed."
        );
        assert_eq!(error("1: 2\n"), "\n[/1] is not allowed.");
    }

    #[test]
    fn unknown_keys_are_reported_at_their_deepest_path() {
        assert_eq!(
            error("detectors:\n  DoesNotExist:\n    a:\n      b: 1\n      c: 2\n"),
            "\n[/detectors/DoesNotExist/a/b] is not allowed.\n[/detectors/DoesNotExist/a/c] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  DoesNotExist: [1, 2]\n"),
            "\n[/detectors/DoesNotExist] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  DoesNotExist: [1, {a: 1}]\n"),
            "\n[/detectors/DoesNotExist/1/a] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  DoesNotExist: [[{a: 1}]]\n"),
            "\n[/detectors/DoesNotExist/0/0/a] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    enabled: {a: 1}\n"),
            "\n[/detectors/FeatureEnvy/enabled/a] is not allowed."
        );
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    exclude: [{a: 1}]\n"),
            "\n[/detectors/FeatureEnvy/exclude/0/a] is not allowed."
        );
        assert_eq!(
            error("detectors: [{FeatureEnvy: 1}]\n"),
            "\n[/detectors/0/FeatureEnvy] is not allowed."
        );
        assert_eq!(
            error("exclude_paths: {a: 1}\n"),
            "\n[/exclude_paths/a] is not allowed."
        );
    }

    #[test]
    fn an_unknown_key_silences_the_value_errors_of_its_top_level_key() {
        assert_eq!(
            error(
                "detectors:\n  DoesNotExist:\n    enabled: true\n  FeatureEnvy:\n    enabled: foo\n"
            ),
            "\n[/detectors/DoesNotExist/enabled] is not allowed."
        );
        assert_eq!(
            error(
                "directories:\n  b:\n    FeatureEnvy:\n      enabled: 3\n  a:\n    Foo:\n      enabled: 3\n"
            ),
            "\n[/directories/a/Foo/enabled] is not allowed."
        );
        // Other top-level keys still get theirs, after the unknown keys.
        assert_eq!(
            error("exclude_paths: 3\nfoo: 1\n"),
            "\n[/foo] is not allowed.\n[/exclude_paths] must be an array."
        );
        assert_eq!(
            error("detectors:\n  DoesNotExist:\n    enabled: true\nexclude_paths: 3\n"),
            "\n[/detectors/DoesNotExist/enabled] is not allowed.\n[/exclude_paths] must be an array."
        );
    }

    #[test]
    fn value_errors_come_in_schema_order() {
        assert_eq!(
            error(
                "detectors:\n  FeatureEnvy:\n    enabled: true\n  Attribute:\n    exclude: 3\n  DataClump:\n    max_copies: x\n    enabled: 3\n"
            ),
            "\n[/detectors/Attribute/exclude] must be an array.\n[/detectors/DataClump/enabled] must be boolean.\n[/detectors/DataClump/max_copies] must be an integer."
        );
        assert_eq!(
            error(
                "directories:\n  b:\n    FeatureEnvy:\n      enabled: 3\n  a:\n    FeatureEnvy:\n      enabled: 3\ndetectors:\n  FeatureEnvy:\n    enabled: 3\n"
            ),
            "\n[/detectors/FeatureEnvy/enabled] must be boolean.\n[/directories/b/FeatureEnvy/enabled] must be boolean.\n[/directories/a/FeatureEnvy/enabled] must be boolean."
        );
    }

    #[test]
    fn filled_rules() {
        assert_eq!(error("detectors:\n"), "\n[/detectors] must be filled.");
        assert_eq!(error("detectors: []\n"), "\n[/detectors] must be filled.");
        assert_eq!(error("detectors: 3\n"), UNRECOGNIZED);
        assert_eq!(
            error("detectors:\n  TooManyStatements:\n"),
            "\n[/detectors/TooManyStatements] must be filled."
        );
        assert_eq!(
            error("detectors:\n  TooManyStatements: 3\n"),
            "\n[/detectors/TooManyStatements] must be a hash."
        );
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    enabled:\n"),
            "\n[/detectors/FeatureEnvy/enabled] must be filled."
        );
        assert_eq!(
            error("detectors:\n  FeatureEnvy:\n    exclude:\n"),
            "\n[/detectors/FeatureEnvy/exclude] must be an array."
        );
        assert_eq!(
            check("detectors:\n  FeatureEnvy:\n    exclude: ''\n"),
            Ok(())
        );
    }

    #[test]
    fn integers_follow_params_coercion() {
        for good in [
            "8", "'8'", "'010'", "'1_000'", "'+5'", "' 8 '", "8.5", "0x10", "-1",
        ] {
            assert_eq!(
                check(&format!(
                    "detectors:\n  TooManyStatements:\n    max_statements: {good}\n"
                )),
                Ok(()),
                "{good}"
            );
        }
        for bad in ["'0x10'", "'8.5'", "1e3", "true", "[1]", ".nan"] {
            assert_eq!(
                error(&format!(
                    "detectors:\n  TooManyStatements:\n    max_statements: {bad}\n"
                )),
                "\n[/detectors/TooManyStatements/max_statements] must be an integer.",
                "{bad}"
            );
        }
        for empty in ["''", "", "[]", "{}"] {
            assert_eq!(
                error(&format!(
                    "detectors:\n  TooManyStatements:\n    max_statements: {empty}\n"
                )),
                "\n[/detectors/TooManyStatements/max_statements] must be filled.",
                "{empty}"
            );
        }
    }

    #[test]
    fn long_parameter_list_overrides() {
        assert_eq!(
            check(
                "detectors:\n  LongParameterList:\n    overrides:\n      initialize:\n        max_params: 5\n"
            ),
            Ok(())
        );
        assert_eq!(
            error(
                "detectors:\n  LongParameterList:\n    overrides:\n      foo:\n        max_params: 5\n"
            ),
            "\n[/detectors/LongParameterList/overrides/foo/max_params] is not allowed."
        );
        assert_eq!(
            error(
                "detectors:\n  LongParameterList:\n    overrides:\n      initialize:\n        max_params: 'x'\n"
            ),
            "\n[/detectors/LongParameterList/overrides/initialize/max_params] must be an integer."
        );
        assert_eq!(
            error("detectors:\n  LongParameterList:\n    overrides: {}\n"),
            "\n[/detectors/LongParameterList/overrides] must be filled."
        );
        assert_eq!(
            error("detectors:\n  LongParameterList:\n    overrides: 3\n"),
            "\n[/detectors/LongParameterList/overrides] must be a hash."
        );
        assert_eq!(
            error("detectors:\n  LongParameterList:\n    overrides:\n      initialize: 3\n"),
            "\n[/detectors/LongParameterList/overrides/initialize] must be a hash."
        );
    }

    #[test]
    fn nested_iterators_ignore_iterators_must_be_filled() {
        assert_eq!(
            error("detectors:\n  NestedIterators:\n    ignore_iterators: []\n"),
            "\n[/detectors/NestedIterators/ignore_iterators] must be filled."
        );
        assert_eq!(
            error("detectors:\n  NestedIterators:\n    ignore_iterators:\n"),
            "\n[/detectors/NestedIterators/ignore_iterators] must be an array."
        );
        assert_eq!(
            error("detectors:\n  NestedIterators:\n    ignore_iterators: [x, 1]\n"),
            "\n[/detectors/NestedIterators/ignore_iterators/1] must be a string."
        );
        assert_eq!(
            check("detectors:\n  NestedIterators:\n    ignore_iterators: [tap]\n"),
            Ok(())
        );
    }

    /// ref: spec/reek/configuration/schema_spec.rb:6 ("all detectors present")
    #[test]
    fn has_a_rule_for_every_detector() {
        let names: Vec<&str> = DETECTORS.iter().map(|(name, _)| *name).collect();
        let all: Vec<&str> = crate::detectors::ALL.iter().map(|d| d.smell_type).collect();
        assert_eq!(names, all);
    }

    /// The schema lists the options of each detector's `default_config`.
    #[test]
    fn allows_every_option_a_detector_has() {
        // The schema may add keys the defaults lack (`overrides`), never the
        // other way round, and it names no detector option that does not exist.
        for detector in crate::detectors::ALL {
            let allowed = options(detector.smell_type).unwrap();
            let keys = detector.configuration_keys();
            for key in &keys {
                assert!(
                    allowed.iter().any(|(name, _)| name == key),
                    "{}: {key}",
                    detector.smell_type
                );
            }
            for (name, _) in allowed {
                assert!(
                    keys.iter().any(|k| k == name) || *name == *"overrides",
                    "{}: schema-only key {name}",
                    detector.smell_type
                );
            }
        }
    }

    #[test]
    fn coerces_validated_values_to_their_schema_types() {
        let src = "detectors:
  FeatureEnvy:
    enabled: 'no'
    exclude: ''
  TooManyStatements:
    enabled: 1
    max_statements: '8'
  LongParameterList:
    max_params: 4.7
    overrides:
      initialize:
        max_params: ' 6 '
directories:
  lib:
    UtilityFunction:
      public_methods_only: 'Y'
exclude_paths: ''
";
        let Value::Map(config) = yaml::load(src, yaml::FILE).unwrap() else {
            panic!()
        };
        assert_eq!(validate(&Value::Map(config.clone())), Ok(()));
        let config = coerce(&config);
        let expected = yaml::load(
            "detectors:
  FeatureEnvy:
    enabled: false
    exclude: []
  TooManyStatements:
    enabled: true
    max_statements: 8
  LongParameterList:
    max_params: 4
    overrides:
      initialize:
        max_params: 6
directories:
  lib:
    UtilityFunction:
      public_methods_only: true
exclude_paths: []
",
            yaml::FILE,
        )
        .unwrap();
        assert_eq!(Value::Map(config), expected);
    }
}
