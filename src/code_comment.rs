//! Detector options in source comments: `# :reek:NilCheck { enabled: false }`.
//!
//! ref: lib/reek/code_comment.rb
//!
//! The options are a YAML flow mapping that ends at the first `}` on the
//! line. Psych reads them with only Regexp permitted, so
//! `!ruby/regexp /process_/i` is a `Value::Regex` (Ruby's `i`, `m` and `x`
//! flags become the inline flags `i`, `s` and `x`; `n` is dropped), while a
//! Symbol, a Date or a Time is refused.

use crate::config::value::{Map, Value};
use crate::config::yaml::{self, is_ruby_space};
use crate::detectors;
use crate::errors::ReekError;
use crate::smell_warning::documentation_link;
use regex::Regex;
use std::sync::LazyLock;

/// `/:reek:(\w+)(:?\s*)(\{.*?\})?/`, with Ruby's ASCII `\w` and `\s`.
///
/// ref: code_comment.rb CONFIGURATION_REGEX
static CONFIGURATION_REGEX: LazyLock<Option<Regex>> = LazyLock::new(|| {
    // One that failed to compile would find no directive; the tests show it.
    Regex::new(r":reek:([A-Za-z0-9_]+)(:?[ \t\n\x0B\x0C\r]*)(\{.*?\})?").ok()
});

/// ref: code_comment.rb DISABLE_DETECTOR_CONFIGURATION
const DISABLE_DETECTOR_CONFIGURATION: &str = "{ enabled: false }";
/// ref: code_comment.rb MINIMUM_CONTENT_LENGTH
const MINIMUM_CONTENT_LENGTH: usize = 2;

/// The `:reek:` directives in one comment.
#[derive(Debug, Clone, Default)]
pub struct CodeComment {
    /// Detector name → its options, as a `Value::Map`.
    pub config: Map,
}

impl CodeComment {
    /// Parses the directives in `comment`, which belongs to the expression
    /// starting on `line` of `source`. A directive without options disables
    /// its detector; a later directive for the same detector replaces an
    /// earlier one.
    ///
    /// ref: code_comment.rb#initialize
    ///
    /// # Errors
    ///
    /// An unknown detector, an unknown option, options that are not a YAML
    /// hash, or the legacy `:reek:Foo:` separator.
    pub fn parse(comment: &str, line: u32, source: &str) -> Result<CodeComment, ReekError> {
        let mut config = Map::new();
        let Some(regex) = CONFIGURATION_REGEX.as_ref() else {
            return Ok(CodeComment { config });
        };
        let place = Place {
            original_comment: comment,
            line,
            source,
        };
        for captures in regex.captures_iter(comment) {
            let group = |i: usize| captures.get(i).map(|m| m.as_str());
            let detector_name = group(1).unwrap_or_default();
            let separator = group(2).unwrap_or_default();
            place.escalate_legacy_separator(separator)?;
            let options = place.validate(detector_name, group(3))?;
            config.insert(detector_name, Value::Map(options));
        }
        Ok(CodeComment { config })
    }

    /// Whether the comment, without directives, has at least two words.
    ///
    /// ref: code_comment.rb#descriptive?
    pub fn descriptive(comment: &str) -> bool {
        sanitized_comment(comment)
            .split(is_ruby_space)
            .filter(|word| !word.is_empty())
            .count()
            >= MINIMUM_CONTENT_LENGTH
    }
}

/// The comment without directives, `#` signs and runs of blanks.
///
/// ref: code_comment.rb#sanitized_comment, SANITIZE_REGEX
fn sanitized_comment(comment: &str) -> String {
    let without_directives = match CONFIGURATION_REGEX.as_ref() {
        Some(regex) => regex.replace_all(comment, ""),
        None => comment.into(),
    };
    let mut out = String::new();
    let mut in_run = false;
    for c in without_directives.chars() {
        if c == '#' || is_ruby_space(c) {
            if !in_run {
                out.push(' ');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    // Ruby's `strip` also drops NULs.
    out.trim_matches(|c| is_ruby_space(c) || c == '\0')
        .to_string()
}

/// The comment being parsed and where it is, for the error messages.
struct Place<'a> {
    original_comment: &'a str,
    line: u32,
    source: &'a str,
}

impl Place<'_> {
    /// ref: code_comment.rb#escalate_legacy_separator
    fn escalate_legacy_separator(&self, separator: &str) -> Result<(), ReekError> {
        if separator.starts_with(':') {
            return Err(self.legacy_comment_separator_error());
        }
        Ok(())
    }

    /// The detector's options, checked: they parse, the detector exists, and
    /// it has every option given. In that order, as the gem evaluates
    /// `given_configuration_keys.subset? valid_detector_keys`.
    ///
    /// ref: code_comment.rb CodeCommentValidator#validate, #parsed_options
    fn validate(&self, detector_name: &str, options: Option<&str>) -> Result<Map, ReekError> {
        let Ok(Value::Map(parsed)) = yaml::load(
            options.unwrap_or(DISABLE_DETECTOR_CONFIGURATION),
            yaml::COMMENT,
        ) else {
            return Err(self.garbage_detector_configuration_error(detector_name));
        };
        let Some(detector) = detectors::lookup(detector_name) else {
            return Err(self.bad_detector_error(detector_name));
        };
        let valid = detector.configuration_keys();
        let offensive: Vec<String> = parsed
            .keys()
            .filter(|key| !valid.iter().any(|v| v == key))
            .map(|key| format!("'{key}'"))
            .collect();
        if !offensive.is_empty() {
            return Err(self.bad_configuration_key_error(detector_name, &offensive.join(", ")));
        }
        Ok(parsed)
    }

    /// ref: errors/bad_detector_in_comment_error.rb
    fn bad_detector_error(&self, detector: &str) -> ReekError {
        let Place {
            original_comment,
            line,
            source,
        } = self;
        ReekError::new(format!(
            "\nError: You are trying to configure an unknown smell detector '{detector}' in one\n\
             of your source code comments.\n\
             The source is '{source}' and the comment belongs to the expression starting in line {line}.\n\
             Here's the original comment:\n\
             \n\
             {original_comment}\n\
             \n\
             Please see the Reek docs for:\n  \
             * how to configure Reek via source code comments: {}\n  \
             * what smell detectors are available: {}\n\
             Update the offensive comment (or remove it if no longer applicable) and re-run Reek.\n\n",
            documentation_link("Smell Suppression"),
            documentation_link("Code Smells"),
        ))
    }

    /// ref: errors/garbage_detector_configuration_in_comment_error.rb
    fn garbage_detector_configuration_error(&self, detector: &str) -> ReekError {
        let Place {
            original_comment,
            line,
            source,
        } = self;
        ReekError::new(format!(
            "\nError: You are trying to configure the smell detector '{detector}'.\n\
             Unfortunately we cannot parse the configuration you have given.\n\
             The source is '{source}' and the comment belongs to the expression starting in line {line}.\n\
             Here's the original comment:\n\
             \n\
             {original_comment}\n\
             \n\
             Please see the Reek docs for:\n  \
             * how to configure Reek via source code comments: {}\n  \
             * what smell detectors are available: {}\n\
             Update the offensive comment (or remove it if no longer applicable) and re-run Reek.\n\n",
            documentation_link("Smell Suppression"),
            documentation_link("Code Smells"),
        ))
    }

    /// ref: errors/bad_detector_configuration_key_in_comment_error.rb
    fn bad_configuration_key_error(&self, detector: &str, option: &str) -> ReekError {
        let Place {
            original_comment,
            line,
            source,
        } = self;
        ReekError::new(format!(
            "\nError: You are trying to configure the smell detector '{detector}'\n\
             in one of your source code comments with the unknown option {option}.\n\
             The source is '{source}' and the comment belongs to the expression starting in line {line}.\n\
             Here's the original comment:\n\
             \n\
             {original_comment}\n\
             \n\
             Please see the Reek docs for:\n  \
             * how to configure Reek via source code comments: {}\n  \
             * what basic options are available: {}\n  \
             * what custom options are available by checking the detector specific documentation in /docs\n\
             Update the offensive comment (or remove it if no longer applicable) and re-run Reek.\n\n",
            documentation_link("Smell Suppression"),
            documentation_link("Basic Smell Options"),
        ))
    }

    /// ref: errors/legacy_comment_separator_error.rb
    fn legacy_comment_separator_error(&self) -> ReekError {
        let Place {
            original_comment,
            line,
            source,
        } = self;
        ReekError::new(format!(
            "Error: You are using the legacy configuration format (including three\n\
             colons) to configure Reek in one your source code comments.\n\
             \n\
             The source is '{source}' and the comment belongs to the expression\n\
             starting in line {line}.\n\
             \n\
             Here's the original comment:\n\
             \n\
             {original_comment}\n\
             \n\
             Please see the Reek docs for information on how to configure Reek via\n\
             source code comments: {}\n\
             \n\
             Update the offensive comment and re-run Reek.\n\n",
            documentation_link("Smell Suppression"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::value::{Pattern, Value};

    fn config(comment: &str) -> Map {
        CodeComment::parse(comment, 1, "string").unwrap().config
    }

    fn options(comment: &str, detector: &str) -> Map {
        config(comment)
            .get(detector)
            .and_then(Value::as_map)
            .unwrap_or_else(|| panic!("no {detector} in {comment:?}"))
            .clone()
    }

    fn error(comment: &str) -> ReekError {
        CodeComment::parse(comment, 7, "lib/foo.rb").unwrap_err()
    }

    /// ref: spec/reek/code_comment_spec.rb:7
    #[test]
    fn an_empty_comment_is_not_descriptive_and_has_no_config() {
        assert!(!CodeComment::descriptive(""));
        assert!(config("").is_empty());
    }

    /// ref: spec/reek/code_comment_spec.rb:19
    #[test]
    fn descriptive() {
        // rejects an empty comment
        assert!(!CodeComment::descriptive("#"));
        // rejects a 1-word comment
        assert!(!CodeComment::descriptive("# alpha\n#  "));
        // accepts a 2-word comment
        assert!(CodeComment::descriptive("# alpha bravo  "));
        // accepts a multi-word comment
        assert!(CodeComment::descriptive(
            "# alpha bravo \n# charlie \n   # delta "
        ));
        // directives are not words
        assert!(!CodeComment::descriptive(
            "# :reek:DuplicateMethodCall { max_calls: 3 }\n# alpha"
        ));
    }

    /// ref: spec/reek/code_comment_spec.rb:42
    #[test]
    fn parses_hashed_options() {
        let options = options(
            "# :reek:DuplicateMethodCall { max_calls: 3 }",
            "DuplicateMethodCall",
        );
        assert_eq!(options.get("max_calls"), Some(&Value::Int(3)));
    }

    /// ref: spec/reek/code_comment_spec.rb:51
    #[test]
    fn parses_multiple_hashed_options() {
        let comment = "        # :reek:DuplicateMethodCall { max_calls: 3 }\n        # :reek:NestedIterators { enabled: true }\n";
        let config = config(comment);
        assert_eq!(
            config.keys().collect::<Vec<_>>(),
            ["DuplicateMethodCall", "NestedIterators"]
        );
        assert_eq!(
            options(comment, "DuplicateMethodCall").get("max_calls"),
            Some(&Value::Int(3))
        );
        assert_eq!(
            options(comment, "NestedIterators").get("enabled"),
            Some(&Value::Bool(true))
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:63
    #[test]
    fn parses_multiple_hashed_options_on_the_same_line() {
        let comment = "        #:reek:DuplicateMethodCall { max_calls: 3 } and :reek:NestedIterators { enabled: true }\n";
        assert_eq!(
            options(comment, "DuplicateMethodCall").get("max_calls"),
            Some(&Value::Int(3))
        );
        assert_eq!(
            options(comment, "NestedIterators").get("enabled"),
            Some(&Value::Bool(true))
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:75
    #[test]
    fn parses_multiple_unhashed_options_on_the_same_line() {
        let comment = "# :reek:DuplicateMethodCall and :reek:NestedIterators";
        for detector in ["DuplicateMethodCall", "NestedIterators"] {
            assert_eq!(
                options(comment, detector).get("enabled"),
                Some(&Value::Bool(false))
            );
        }
    }

    /// ref: spec/reek/code_comment_spec.rb:86
    #[test]
    fn disables_the_smell_if_no_options_are_specified() {
        let options = options("# :reek:DuplicateMethodCall", "DuplicateMethodCall");
        assert_eq!(options.get("enabled"), Some(&Value::Bool(false)));
        assert_eq!(options.len(), 1);
    }

    /// ref: spec/reek/code_comment_spec.rb:95
    #[test]
    fn does_not_disable_the_smell_if_options_are_specified() {
        let given = options(
            "# :reek:DuplicateMethodCall { max_calls: 3 }",
            "DuplicateMethodCall",
        );
        assert!(!given.contains_key("enabled"));
        assert!(options("# :reek:NestedIterators {}", "NestedIterators").is_empty());
    }

    /// ref: spec/reek/code_comment_spec.rb:102
    #[test]
    fn ignores_smells_after_a_space() {
        assert!(!config("# :reek: DuplicateMethodCall").contains_key("DuplicateMethodCall"));
    }

    /// ref: spec/reek/code_comment_spec.rb:107
    #[test]
    fn removes_the_configuration_options_from_the_comment() {
        let comment = "        # Actual\n        # :reek:DuplicateMethodCall { max_calls: 3 }\n        # :reek:NestedIterators { enabled: true }\n        # comment\n";
        assert_eq!(sanitized_comment(comment), "Actual comment");
    }

    /// ref: spec/reek/code_comment_spec.rb:122
    #[test]
    fn an_unknown_detector_is_an_error() {
        let err = error("# :reek:DoesNotExist");
        assert_eq!(
            err.message,
            "\nError: You are trying to configure an unknown smell detector 'DoesNotExist' in one
of your source code comments.
The source is 'lib/foo.rb' and the comment belongs to the expression starting in line 7.
Here's the original comment:

# :reek:DoesNotExist

Please see the Reek docs for:
  * how to configure Reek via source code comments: https://github.com/troessner/reek/blob/v6.6.0/docs/Smell-Suppression.md
  * what smell detectors are available: https://github.com/troessner/reek/blob/v6.6.0/docs/Code-Smells.md
Update the offensive comment (or remove it if no longer applicable) and re-run Reek.

"
        );
        assert_eq!(err.long_message, err.message);
    }

    /// ref: spec/reek/code_comment_spec.rb:130
    #[test]
    fn options_that_do_not_parse_are_an_error() {
        let err = error("# :reek:UncommunicativeMethodName { thats: a: bad: config }");
        assert_eq!(
            err.message,
            "\nError: You are trying to configure the smell detector 'UncommunicativeMethodName'.
Unfortunately we cannot parse the configuration you have given.
The source is 'lib/foo.rb' and the comment belongs to the expression starting in line 7.
Here's the original comment:

# :reek:UncommunicativeMethodName { thats: a: bad: config }

Please see the Reek docs for:
  * how to configure Reek via source code comments: https://github.com/troessner/reek/blob/v6.6.0/docs/Smell-Suppression.md
  * what smell detectors are available: https://github.com/troessner/reek/blob/v6.6.0/docs/Code-Smells.md
Update the offensive comment (or remove it if no longer applicable) and re-run Reek.

"
        );
        // The options are parsed before the detector is looked up.
        assert!(
            error("# :reek:DoesNotExist { a: [ }")
                .message
                .contains("cannot parse")
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:139
    #[test]
    fn the_legacy_separator_is_an_error() {
        let err = error("# Actual\n# :reek:DuplicateMethodCall:");
        assert_eq!(
            err.message,
            "Error: You are using the legacy configuration format (including three
colons) to configure Reek in one your source code comments.

The source is 'lib/foo.rb' and the comment belongs to the expression
starting in line 7.

Here's the original comment:

# Actual
# :reek:DuplicateMethodCall:

Please see the Reek docs for information on how to configure Reek via
source code comments: https://github.com/troessner/reek/blob/v6.6.0/docs/Smell-Suppression.md

Update the offensive comment and re-run Reek.

"
        );
        // Before anything else is checked.
        assert!(
            error("# :reek:DoesNotExist: { a: [ }")
                .message
                .contains("legacy")
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:148
    #[test]
    fn misspelled_basic_options_are_an_error() {
        let err = error("# :reek:UncommunicativeMethodName { exlude: alfa, nabled: true }");
        assert_eq!(
            err.message,
            "\nError: You are trying to configure the smell detector 'UncommunicativeMethodName'
in one of your source code comments with the unknown option 'exlude', 'nabled'.
The source is 'lib/foo.rb' and the comment belongs to the expression starting in line 7.
Here's the original comment:

# :reek:UncommunicativeMethodName { exlude: alfa, nabled: true }

Please see the Reek docs for:
  * how to configure Reek via source code comments: https://github.com/troessner/reek/blob/v6.6.0/docs/Smell-Suppression.md
  * what basic options are available: https://github.com/troessner/reek/blob/v6.6.0/docs/Basic-Smell-Options.md
  * what custom options are available by checking the detector specific documentation in /docs
Update the offensive comment (or remove it if no longer applicable) and re-run Reek.

"
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:158
    #[test]
    fn correctly_spelled_basic_options_are_fine() {
        let options = options(
            "# :reek:UncommunicativeMethodName { exclude: alfa, enabled: true }",
            "UncommunicativeMethodName",
        );
        assert_eq!(options.get("exclude"), Some(&Value::Str("alfa".into())));
    }

    /// ref: spec/reek/code_comment_spec.rb:167
    #[test]
    fn unknown_custom_options_are_an_error() {
        let err = error("# :reek:DataClump { mx_copies: 4, mn_clump_size: 3 }");
        assert!(
            err.message
                .contains("with the unknown option 'mx_copies', 'mn_clump_size'."),
            "{}",
            err.message
        );
    }

    /// ref: spec/reek/code_comment_spec.rb:177
    ///
    /// The spec uses `DataClump { max_copies: 4, min_clump_size: 3 }`.
    #[test]
    fn valid_custom_options_are_fine() {
        let options = options(
            "# :reek:TooManyStatements { max_statements: 4, exclude: [initialize] }",
            "TooManyStatements",
        );
        assert_eq!(options.len(), 2);
    }

    /// ref: features/configuration_via_source_comments/erroneous_source_comments.feature:57
    #[test]
    fn names_only_the_unknown_options() {
        let err = CodeComment::parse(
            "# Test class\n# exclude -> elude and accept -> accipt are bad keys\n# :reek:UncommunicativeMethodName { elude: 'foo', accipt: 'bar', exclude: [] }",
            4,
            "bad_comment.rb",
        )
        .unwrap_err();
        assert!(
            err.message
                .contains("with the unknown option 'elude', 'accipt'.\n"),
            "{}",
            err.message
        );
        assert!(err.message.contains("The source is 'bad_comment.rb'"));
        assert!(
            err.message
                .contains("the comment belongs to the expression starting in line 4")
        );
    }

    /// ref: features/configuration_via_source_comments/well_formed_source_comments.feature:58
    #[test]
    fn reads_regexps_and_leaves_slashed_strings_alone() {
        let options = options(
            "# :reek:TooManyStatements { exclude: [ !ruby/regexp /process_/, /hotel/ ] }",
            "TooManyStatements",
        );
        assert_eq!(
            options.get("exclude"),
            Some(&Value::Array(vec![
                Value::Regex(Pattern::new("process_").unwrap()),
                Value::Str("/hotel/".into()),
            ]))
        );
    }

    #[test]
    fn a_later_directive_for_the_same_detector_wins() {
        let config = config(
            "# :reek:NestedIterators { enabled: true }\n# :reek:Attribute\n# :reek:NestedIterators",
        );
        assert_eq!(
            config.keys().collect::<Vec<_>>(),
            ["NestedIterators", "Attribute"]
        );
        assert_eq!(
            config
                .get("NestedIterators")
                .and_then(Value::as_map)
                .and_then(|o| o.get("enabled")),
            Some(&Value::Bool(false))
        );
    }

    #[test]
    fn options_end_at_the_first_closing_brace_on_the_line() {
        // `{ exclude: [ { a: b }` does not parse.
        assert!(
            error("# :reek:TooManyStatements { exclude: [ { a: b } ] }")
                .message
                .contains("cannot parse")
        );
        // Options on the next line are not options.
        assert_eq!(
            options(
                "# :reek:NestedIterators\n# { enabled: true }",
                "NestedIterators"
            )
            .get("enabled"),
            Some(&Value::Bool(false))
        );
    }

    /// Psych refuses these with a `DisallowedClass` (or, for a bad regexp, a
    /// `RegexpError`), which the gem reports as an IncomprehensibleSourceError.
    #[test]
    fn values_psych_refuses_are_options_that_do_not_parse() {
        for options in [
            "{ max_statements: :foo }",
            "{ max_statements: 2001-01-01 }",
            "{ exclude: [ !ruby/regexp /a(/ ] }",
            "{ exclude: [ !ruby/regexp nope ] }",
        ] {
            let err = error(&format!("# :reek:TooManyStatements {options}"));
            assert!(err.message.contains("cannot parse"), "{options}");
        }
    }

    #[test]
    fn a_key_that_is_not_a_string_is_an_unknown_option() {
        assert!(
            error("# :reek:TooManyStatements { 1: 2 }")
                .message
                .contains("unknown option '1'.")
        );
    }
}
