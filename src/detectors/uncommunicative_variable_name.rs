//! A variable name that does not tell what the variable holds: one letter, a
//! number at the end, or a capital letter (camelCase).
//!
//! ref: lib/reek/smell_detectors/uncommunicative_variable_name.rb

use super::prelude::*;
use super::uncommunicative_method_name::{
    ACCEPT_KEY, NamePatterns, REJECT_KEY, acceptable_name, regexps,
};

/// ref: uncommunicative_variable_name.rb#DEFAULT_REJECT_SET
const DEFAULT_REJECT_SET: &[&str] = &["^.$", "[0-9]$", "[A-Z]"];
/// ref: uncommunicative_variable_name.rb#DEFAULT_ACCEPT_SET
const DEFAULT_ACCEPT_SET: &[&str] = &["^_$"];

/// The scopes a search for assignments and block parameters stays out of.
const SCOPES: &[Kind] = &[Kind::Class, Kind::Module, Kind::Defs, Kind::Def];

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "UncommunicativeVariableName",
    contexts: &[Kind::Module, Kind::Class, Kind::Def, Kind::Defs],
    extra_defaults,
    sniff,
};

/// ref: uncommunicative_variable_name.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(REJECT_KEY, regexps(DEFAULT_REJECT_SET));
    m.insert(ACCEPT_KEY, regexps(DEFAULT_ACCEPT_SET));
    m
}

/// ref: uncommunicative_variable_name.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let accept = NamePatterns::of(s, ACCEPT_KEY);
    let reject = NamePatterns::of(s, REJECT_KEY);
    variable_names(s.exp())
        .into_iter()
        .filter(|(name, _)| uncommunicative_variable_name(&accept, &reject, name))
        .map(|(name, lines)| {
            s.smell_warning(
                lines,
                format!("has the variable name '{name}'"),
                vec![("name", json!(name))],
            )
        })
        .collect()
}

/// The name is checked without its leading sigils, so `@x` is checked as
/// `x`.
///
/// ref: uncommunicative_variable_name.rb#uncommunicative_variable_name?
/// (`name.to_s.gsub(/^[@*&]*/, '')`)
fn uncommunicative_variable_name(accept: &NamePatterns, reject: &NamePatterns, name: &str) -> bool {
    let sanitized_name = name.trim_start_matches(['@', '*', '&']);
    !acceptable_name(accept, reject, sanitized_name)
}

/// Each name with the lines it is set on, in the order the names are first
/// seen: the gem's `Hash.new { |hash, key| hash[key] = [] }`.
type Names = Vec<(String, Vec<u32>)>;

/// ref: uncommunicative_variable_name.rb#variable_names
fn variable_names(exp: &Node) -> Names {
    let mut result = Names::new();
    find_assignment_variable_names(exp, &mut result);
    find_block_argument_variable_names(exp, &mut result);
    result
}

/// A module's instance variables include those set in its methods.
///
/// ref: uncommunicative_variable_name.rb#find_assignment_variable_names
fn find_assignment_variable_names(exp: &Node, accumulator: &mut Names) {
    let mut assignment_nodes = exp.each_node(&[Kind::Lvasgn], SCOPES);
    if matches!(exp.kind, Kind::Class | Kind::Module) {
        assignment_nodes.extend(exp.each_node(&[Kind::Ivasgn], &[Kind::Class, Kind::Module]));
    }
    for asgn in assignment_nodes {
        record(accumulator, asgn.child_str(0).unwrap_or(""), asgn.line());
    }
}

/// A method's own parameters are not searched: only its body is. But when
/// the body is itself a `def`, `each_node` does not skip it (it skips
/// ignored types below the start node only), so that method's parameters
/// count here.
///
/// ref: uncommunicative_variable_name.rb#find_block_argument_variable_names
fn find_block_argument_variable_names(exp: &Node, accumulator: &mut Names) {
    let arg_search_exp = match exp.kind {
        Kind::Class | Kind::Module => Some(exp),
        Kind::Defs | Kind::Def => exp.body(),
        _ => None,
    };
    let Some(arg_search_exp) = arg_search_exp else {
        return;
    };
    for args_node in arg_search_exp.each_node(&[Kind::Args], SCOPES) {
        recursively_record_variable_names(accumulator, args_node);
    }
}

/// ref: uncommunicative_variable_name.rb#recursively_record_variable_names
fn recursively_record_variable_names(accumulator: &mut Names, exp: &Node) {
    for subexp in exp.node_children() {
        if subexp.is(Kind::Mlhs) {
            recursively_record_variable_names(accumulator, subexp);
        } else {
            record_variable_name(exp, &subexp.name(), accumulator);
        }
    }
}

/// The line is the one the parameter list (or the destructuring
/// parentheses) starts on, not the parameter's.
///
/// ref: uncommunicative_variable_name.rb#record_variable_name
fn record_variable_name(exp: &Node, symbol: &str, accumulator: &mut Names) {
    let varname = symbol.strip_prefix('*').unwrap_or(symbol);
    if varname.is_empty() {
        return;
    }
    record(accumulator, varname, exp.line());
}

/// `accumulator[name].push(line)`.
fn record(accumulator: &mut Names, name: &str, line: u32) {
    if let Some((_, lines)) = accumulator.iter_mut().find(|(n, _)| n == name) {
        lines.push(line);
    } else {
        accumulator.push((name.to_string(), vec![line]));
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with, strs};
    use super::*;
    use crate::config::value::Pattern;

    fn re(source: &str) -> Value {
        Value::Regex(Pattern::new(source).unwrap())
    }

    fn names(found: &[SmellWarning]) -> Vec<String> {
        found
            .iter()
            .map(|w| w.parameter("name").unwrap().as_str().unwrap().to_string())
            .collect()
    }

    fn found_names(src: &str) -> Vec<String> {
        names(&smells(&DETECTOR, src))
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let found = smells(&DETECTOR, "      def alfa\n        x = 5\n      end\n");
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "UncommunicativeVariableName");
        assert_eq!(w.lines, vec![2]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "has the variable name 'x'");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![("name".to_string(), json!("x"))]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:22
    #[test]
    fn does_count_all_occurrences() {
        let src = "def alfa\n  x = 3\n  y = 7\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(names(&found), ["x", "y"]);
        assert_eq!(found[0].lines, vec![2]);
        assert_eq!(found[1].lines, vec![3]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:35
    #[test]
    fn does_not_report_use_of_one_letter_instance_variable_names() {
        let src = "class Alfa; def bravo; @x; end; end";
        assert_eq!(found_names(src), Vec::<String>::new());
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:40
    #[test]
    fn reports_one_letter_instance_variable_names_in_assignment() {
        let src = "class Alfa; def bravo(charlie) @x = charlie; end; end";
        let found = smells(&DETECTOR, src);
        assert_eq!(names(&found), ["@x"]);
        assert_eq!(found[0].context, "Alfa");
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:47
    #[test]
    fn does_not_report_single_underscore_as_a_variable_name() {
        assert_eq!(
            found_names("def alfa; _ = bravo(); end"),
            Vec::<String>::new()
        );
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:52
    #[test]
    fn reports_one_letter_names() {
        assert_eq!(found_names("def alfa; x = bravo(); end"), ["x"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:57
    #[test]
    fn reports_names_ending_with_a_digit() {
        assert_eq!(found_names("def alfa; var123 = bravo(); end"), ["var123"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:62
    #[test]
    fn reports_camelcased_names() {
        let src = "def alfa; bravoCharlie = delta(); end";
        assert_eq!(found_names(src), ["bravoCharlie"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:67
    #[test]
    fn reports_a_bad_name_inside_a_block() {
        assert_eq!(found_names("def alfa; bravo.each { x = 42 }; end"), ["x"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:72
    #[test]
    fn reports_variable_name_outside_any_method() {
        assert_eq!(found_names("class Alfa; x = bravo(); end"), ["x"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:77
    #[test]
    fn reports_bad_names_starting_with_an_underscore() {
        let src = "def alfa; _bravoCharlie_42 = delta(); end";
        assert_eq!(found_names(src), ["_bravoCharlie_42"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:84
    #[test]
    fn reports_all_relevant_block_parameters() {
        let src = "def alfa\n  @bravo.map { |x, y| x + y }\nend\n";
        assert_eq!(found_names(src), ["x", "y"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:95
    #[test]
    fn reports_block_parameters_used_outside_of_methods() {
        let src = "class Alfa\n  @bravo.map { |x| x * 2 }\nend\n";
        assert_eq!(found_names(src), ["x"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:105
    #[test]
    fn reports_splatted_block_parameters_correctly() {
        let src = "def alfa\n  @bravo.map { |*y| y << 1 }\nend\n";
        assert_eq!(found_names(src), ["y"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:115
    #[test]
    fn reports_nested_block_parameters() {
        let src = "def alfa\n  @bravo.map { |(x, y)| x + y }\nend\n";
        assert_eq!(found_names(src), ["x", "y"]);
    }

    /// The spec's source has a typo (`def def alfa`) that makes it a syntax
    /// error in Ruby, so `reek_of` passes there without examining anything.
    /// This tests what the example means to test.
    ///
    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:126
    #[test]
    fn reports_splatted_nested_block_parameters() {
        let src = "def alfa\n  @bravo.map { |(x, *y)| x + y }\nend\n";
        assert_eq!(found_names(src), ["x", "y"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:137
    #[test]
    fn reports_deeply_nested_block_parameters() {
        let src = "def alfa\n  @bravo.map { |(x, (y, z))| x + y + z }\nend\n";
        assert_eq!(found_names(src), ["x", "y", "z"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:149
    #[test]
    fn reports_shadowed_block_parameters() {
        let src = "def alfa\n  @bravo.map { |x; y| y = x * 2 }\nend\n";
        assert_eq!(found_names(src), ["x", "y"]);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:164
    #[test]
    fn accept_patterns_make_smelly_names_pass() {
        let src = "def alfa; bravo2 = 42; end";
        assert_eq!(found_names(src), ["bravo2"]);
        for pattern in ["ravo2", "bravo2"] {
            let found = smells_with(&DETECTOR, src, &opts(&[("accept", re(pattern))]));
            assert_eq!(found, vec![], "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:176
    #[test]
    fn reject_patterns_reject_smelly_names() {
        let src = "def alfa; foobar = 42; end";
        assert_eq!(found_names(src), Vec::<String>::new());
        for pattern in ["fooba", "oobar"] {
            let found = smells_with(&DETECTOR, src, &opts(&[("reject", re(pattern))]));
            assert_eq!(names(&found), ["foobar"], "{pattern}");
        }
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:186
    #[test]
    fn default_config_merges_in_the_default_accept_and_reject_patterns() {
        let expected: Map = opts(&[
            ("enabled", Value::Bool(true)),
            ("exclude", Value::Array(vec![])),
            (
                "reject",
                Value::Array(vec![re("^.$"), re("[0-9]$"), re("[A-Z]")]),
            ),
            ("accept", Value::Array(vec![re("^_$")])),
        ]);
        assert_eq!(DETECTOR.default_config(), expected);
    }

    /// ref: spec/reek/smell_detectors/uncommunicative_variable_name_spec.rb:199
    #[test]
    fn contexts_are_classes_modules_and_methods() {
        assert_eq!(
            DETECTOR.contexts,
            &[Kind::Module, Kind::Class, Kind::Def, Kind::Defs]
        );
    }

    #[test]
    fn lines_list_every_assignment_and_block_parameter_in_order() {
        let src = "def alfa\n  x = 1; x = 2\n  bravo { |x| }\n  x = 3\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![2, 2, 4, 3]);
    }

    #[test]
    fn block_parameters_are_reported_on_the_line_of_their_list() {
        let src = "def alfa\n  bravo do |charlie,\n    (x,\n     y)|\n  end\nend\n";
        let found = smells(&DETECTOR, src);
        assert_eq!(names(&found), ["x", "y"]);
        assert!(found.iter().all(|w| w.lines == vec![3]));
    }

    #[test]
    fn a_method_whose_body_is_a_method_counts_its_parameters() {
        let found = smells(&DETECTOR, "def alfa\n  def bravo(x); end\nend\n");
        let contexts: Vec<&str> = found.iter().map(|w| w.context.as_str()).collect();
        assert_eq!(contexts, ["alfa"]);
        let found = smells(&DETECTOR, "def alfa\n  def bravo(x); end\n  1\nend\n");
        assert_eq!(found, vec![]);
    }

    #[test]
    fn nested_scopes_are_reported_in_their_own_context() {
        let src =
            "class Alfa\n  x = 1\n  def bravo; y = 2; end\n  class Charlie; z = 3; end\nend\n";
        let found = smells(&DETECTOR, src);
        let got: Vec<(&str, String)> = found
            .iter()
            .map(|w| (w.context.as_str(), names(std::slice::from_ref(w)).remove(0)))
            .collect();
        assert_eq!(
            got,
            [
                ("Alfa", "x".to_string()),
                ("Alfa#bravo", "y".to_string()),
                ("Alfa::Charlie", "z".to_string())
            ]
        );
    }

    #[test]
    fn sigils_are_not_part_of_the_checked_name() {
        let src = "class Alfa; def bravo; @_ = 1; @charlie1 = 2; end; end";
        assert_eq!(found_names(src), ["@charlie1"]);
    }

    #[test]
    fn string_patterns_are_regexps() {
        let src = "def alfa; x = 1; xy = 2; end";
        let found = smells_with(&DETECTOR, src, &opts(&[("reject", strs(&["^x."]))]));
        assert_eq!(names(&found), ["xy"]);
    }
}
