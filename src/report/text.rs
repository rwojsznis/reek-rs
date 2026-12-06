//! The text report, the default.
//!
//! ref: report/text_report.rb, heading_formatter.rb, location_formatter.rb,
//! simple_warning_formatter.rb, documentation_link_warning_formatter.rb,
//! progress_formatter.rb
//!
//! The gem prints the progress header when the report is created and one
//! progress mark per source as it is examined, then everything else at
//! `show`. `progress_header`, `progress` and `show` are those three steps.

use super::Examined;
use super::color::{Color, paint};
use crate::smell_warning::SmellWarning;
use std::fmt::Write;

/// How each warning shows where it is. ref: report.rb#LOCATION_FORMATTERS
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocationFormat {
    /// `[1, 5]:` — the default.
    #[default]
    Numbers,
    /// Nothing (`--no-line-numbers`).
    Plain,
    /// `file.rb:1: ` (`--single-line`).
    SingleLine,
}

/// The text report's options, as the CLI sets them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextOptions {
    /// Rainbow enabled (`--[no-]color`).
    pub colored: bool,
    pub location: LocationFormat,
    /// `--[no-]documentation`: a docs link after each warning.
    pub show_links: bool,
    /// `--[no-]empty-headings`: a heading for clean sources too.
    pub show_empty: bool,
    /// `--[no-]progress`: the dots formatter rather than the quiet one.
    pub progress: bool,
    /// `--sort-by smelliness`.
    pub sort_by_smelliness: bool,
}

impl Default for TextOptions {
    /// The defaults off a terminal. ref: cli/options.rb#initialize
    fn default() -> TextOptions {
        TextOptions {
            colored: false,
            location: LocationFormat::Numbers,
            show_links: true,
            show_empty: false,
            progress: false,
            sort_by_smelliness: false,
        }
    }
}

/// The whole report: progress header, one mark per source, then `show`.
pub fn render(examined: &[Examined], options: &TextOptions) -> String {
    let mut out = progress_header(examined.len(), options);
    for ex in examined {
        out.push_str(&progress(ex.smelly(), options));
    }
    out.push_str(&show(examined.to_vec(), options));
    out
}

/// Printed before any source is examined. ref: ProgressFormatter::Dots#header
pub fn progress_header(sources_count: usize, options: &TextOptions) -> String {
    if options.progress {
        format!("Inspecting {sources_count} file(s):\n")
    } else {
        String::new()
    }
}

/// Printed as each source is examined: a green `.` for a clean one, a red
/// `S` for a smelly one. ref: ProgressFormatter::Dots#progress
pub fn progress(smelly: bool, options: &TextOptions) -> String {
    if !options.progress {
        String::new()
    } else if smelly {
        paint("S", Color::Red, options.colored)
    } else {
        paint(".", Color::Green, options.colored)
    }
}

/// Everything after the progress marks. ref: text_report.rb#show
pub fn show(mut examined: Vec<Examined>, options: &TextOptions) -> String {
    let total: usize = examined.iter().map(Examined::smells_count).sum();
    if total > 0 && options.sort_by_smelliness {
        // ref: text_report.rb#sort_examiners — `sort_by!(&:smells_count).reverse!`.
        // Ruby's sort is not stable; a stable sort then a reverse gives what
        // it gives on small inputs: ties in reverse order.
        examined.sort_by_key(Examined::smells_count);
        examined.reverse();
    }
    let mut out = String::new();
    if options.progress {
        out.push_str("\n\n");
    }
    for summary in examined.iter().map(|ex| summarize(ex, *options)) {
        if !summary.is_empty() {
            puts(&mut out, &summary);
        }
    }
    if examined.len() > 1 {
        let color = if total > 0 { Color::Red } else { Color::Green };
        let plural = if total == 1 { "" } else { "s" };
        out.push_str(&paint(
            &format!("{total} total warning{plural}\n"),
            color,
            options.colored,
        ));
    }
    out
}

/// ref: text_report.rb#summarize_single_examiner
fn summarize(examined: &Examined, options: TextOptions) -> String {
    let mut result = header(examined, options);
    if examined.smelly() {
        let list: Vec<String> = examined
            .smells
            .iter()
            .map(|w| format!("  {}", format_warning(w, &options)))
            .collect();
        let _ = write!(result, ":\n{}", list.join("\n"));
    }
    result
}

/// ref: heading_formatter.rb#header, #formatted_header
fn header(examined: &Examined, options: TextOptions) -> String {
    if !(options.show_empty || examined.smelly()) {
        return String::new();
    }
    let count = examined.smells_count();
    let mut result = paint(
        &format!("{} -- ", examined.origin),
        Color::Cyan,
        options.colored,
    );
    result.push_str(&paint(
        &format!("{count} warning"),
        Color::Yellow,
        options.colored,
    ));
    if count != 1 {
        result.push_str(&paint("s", Color::Yellow, options.colored));
    }
    result
}

/// ref: simple_warning_formatter.rb#format,
/// documentation_link_warning_formatter.rb#format
pub fn format_warning(warning: &SmellWarning, options: &TextOptions) -> String {
    let mut out = format!(
        "{}{}",
        location(warning, options.location),
        warning.base_message()
    );
    if options.show_links {
        let _ = write!(out, " [{}]", warning.explanatory_link());
    }
    out
}

/// ref: location_formatter.rb
pub fn location(warning: &SmellWarning, format: LocationFormat) -> String {
    match format {
        LocationFormat::Plain => String::new(),
        LocationFormat::Numbers => {
            let mut lines = warning.lines.clone();
            lines.sort_unstable();
            format!("{}:", inspect_lines(&lines))
        }
        LocationFormat::SingleLine => {
            let first = warning
                .lines
                .iter()
                .min()
                .map_or_else(String::new, ToString::to_string);
            format!("{}:{first}: ", warning.source)
        }
    }
}

/// `Array#inspect` of line numbers: `[1, 2]`.
pub(crate) fn inspect_lines(lines: &[u32]) -> String {
    let items: Vec<String> = lines.iter().map(ToString::to_string).collect();
    format!("[{}]", items.join(", "))
}

/// Ruby's `puts`: a newline unless the text already ends with one.
fn puts(out: &mut String, text: &str) {
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::{simple_smells, warning};

    fn plain() -> TextOptions {
        TextOptions {
            show_links: false,
            ..TextOptions::default()
        }
    }

    fn colored() -> TextOptions {
        TextOptions {
            colored: true,
            ..plain()
        }
    }

    fn clean(origin: &str) -> Examined {
        Examined::new(origin, vec![])
    }

    fn smelly(origin: &str) -> Examined {
        Examined::new(origin, simple_smells())
    }

    #[test]
    fn a_single_empty_source_reports_nothing() {
        // ref: spec/reek/report/text_report_spec.rb:12
        assert_eq!(render(&[clean("string")], &plain()), "");
    }

    #[test]
    fn clean_sources_show_only_the_total() {
        // ref: spec/reek/report/text_report_spec.rb:31
        assert_eq!(
            render(&[clean("string"), clean("string")], &plain()),
            "0 total warnings\n"
        );
        // ref: spec/reek/report/text_report_spec.rb:42
        assert_eq!(
            render(&[clean("string"), clean("string")], &colored()),
            "\x1b[32m0 total warnings\n\x1b[0m"
        );
    }

    #[test]
    fn smelly_sources_have_headings_and_a_total() {
        // ref: spec/reek/report/text_report_spec.rb:53
        let out = render(&[smelly("string"), smelly("string")], &plain());
        assert_eq!(
            out,
            "string -- 2 warnings:\n\
             \x20 [1]:UncommunicativeParameterName: simple has the parameter name 'a'\n\
             \x20 [1]:UtilityFunction: simple doesn't depend on instance state (maybe move it to another class?)\n\
             string -- 2 warnings:\n\
             \x20 [1]:UncommunicativeParameterName: simple has the parameter name 'a'\n\
             \x20 [1]:UtilityFunction: simple doesn't depend on instance state (maybe move it to another class?)\n\
             4 total warnings\n"
        );
    }

    #[test]
    fn colors_the_heading_and_the_total() {
        // ref: spec/reek/report/text_report_spec.rb:76
        let out = render(&[smelly("string"), smelly("string")], &colored());
        assert!(
            out.starts_with("\x1b[36mstring -- \x1b[0m\x1b[33m2 warning\x1b[0m\x1b[33ms\x1b[0m:\n"),
            "{out:?}"
        );
        // ref: spec/reek/report/text_report_spec.rb:81
        assert!(
            out.ends_with("\x1b[31m4 total warnings\n\x1b[0m"),
            "{out:?}"
        );
    }

    #[test]
    fn one_warning_is_singular() {
        let ex = Examined::new(
            "a.rb",
            vec![warning("NilCheck", "Foo#bar", "performs a nil-check", &[3])],
        );
        assert_eq!(
            render(std::slice::from_ref(&ex), &plain()),
            "a.rb -- 1 warning:\n  [3]:NilCheck: Foo#bar performs a nil-check\n"
        );
        assert_eq!(
            render(&[ex], &colored()),
            "\x1b[36ma.rb -- \x1b[0m\x1b[33m1 warning\x1b[0m:\n  [3]:NilCheck: Foo#bar performs a nil-check\n"
        );
        let one = Examined::new(
            "a.rb",
            vec![warning("NilCheck", "Foo#bar", "performs a nil-check", &[3])],
        );
        assert!(render(&[one, clean("b.rb")], &plain()).ends_with("1 total warning\n"));
    }

    #[test]
    fn empty_headings_show_clean_sources() {
        // ref: features/reports/reports.feature:80
        let options = TextOptions {
            show_empty: true,
            ..plain()
        };
        assert_eq!(
            render(
                &[clean("clean/clean_one.rb"), clean("clean/clean_two.rb")],
                &options
            ),
            "clean/clean_one.rb -- 0 warnings\nclean/clean_two.rb -- 0 warnings\n0 total warnings\n"
        );
    }

    #[test]
    fn documentation_links_follow_each_warning() {
        // ref: features/reports/reports.feature:186
        let options = TextOptions::default();
        let out = render(&[smelly("string")], &options);
        assert!(out.contains(
            "  [1]:UtilityFunction: simple doesn't depend on instance state (maybe move it to another class?) \
             [https://github.com/troessner/reek/blob/v6.6.0/docs/Utility-Function.md]\n"
        ), "{out}");
    }

    #[test]
    fn location_formats() {
        // ref: spec/reek/report/location_formatter_spec.rb
        let mut w = warning("X", "C", "m", &[11, 9, 250, 100]);
        w.source = "dummy_file".into();
        assert_eq!(location(&w, LocationFormat::Plain), "");
        assert_eq!(location(&w, LocationFormat::Numbers), "[9, 11, 100, 250]:");
        assert_eq!(location(&w, LocationFormat::SingleLine), "dummy_file:9: ");
    }

    #[test]
    fn progress_dots() {
        // ref: spec/reek/report/progress_formatter_spec.rb
        let options = TextOptions {
            progress: true,
            ..plain()
        };
        assert_eq!(progress_header(23, &options), "Inspecting 23 file(s):\n");
        assert_eq!(progress(false, &options), ".");
        assert_eq!(progress(true, &options), "S");
        let colored = TextOptions {
            colored: true,
            ..options
        };
        assert_eq!(progress(false, &colored), "\x1b[32m.\x1b[0m");
        assert_eq!(progress(true, &colored), "\x1b[31mS\x1b[0m");
        // ref: features/command_line_interface/show_progress.feature:9
        let out = render(
            &[
                clean("mixed_files/clean.rb"),
                smelly("mixed_files/dirty.rb"),
            ],
            &options,
        );
        assert!(
            out.starts_with("Inspecting 2 file(s):\n.S\n\nmixed_files/dirty.rb -- 2 warnings:\n"),
            "{out}"
        );
    }

    #[test]
    fn quiet_progress_prints_nothing() {
        // ref: spec/reek/report/progress_formatter_spec.rb:43
        let options = plain();
        assert_eq!(progress_header(23, &options), "");
        assert_eq!(progress(true, &options), "");
        assert_eq!(show(vec![], &options), "");
    }

    #[test]
    fn sorting_by_smelliness_puts_ties_in_reverse_order() {
        // ref: features/reports/reports.feature:47
        let options = TextOptions {
            sort_by_smelliness: true,
            ..plain()
        };
        let one = Examined::new("one.rb", vec![warning("A", "C", "m", &[1])]);
        let out = render(
            &[one, smelly("dirty_one.rb"), smelly("dirty_two.rb")],
            &options,
        );
        let headings: Vec<&str> = out.lines().filter(|l| l.contains(" -- ")).collect();
        assert_eq!(
            headings,
            [
                "dirty_two.rb -- 2 warnings:",
                "dirty_one.rb -- 2 warnings:",
                "one.rb -- 1 warning:"
            ]
        );
    }

    #[test]
    fn sorting_waits_for_a_smell() {
        let options = TextOptions {
            sort_by_smelliness: true,
            show_empty: true,
            ..plain()
        };
        let out = render(&[clean("a.rb"), clean("b.rb")], &options);
        assert_eq!(
            out,
            "a.rb -- 0 warnings\nb.rb -- 0 warnings\n0 total warnings\n"
        );
    }

    #[test]
    fn single_line_format() {
        // ref: features/reports/reports.feature:149
        let options = TextOptions {
            location: LocationFormat::SingleLine,
            ..plain()
        };
        let mut w = warning(
            "UncommunicativeMethodName",
            "Smelly#x",
            "has the name 'x'",
            &[4],
        );
        w.source = "smelly.rb".into();
        assert_eq!(
            render(&[Examined::new("smelly.rb", vec![w])], &options),
            "smelly.rb -- 1 warning:\n  smelly.rb:4: UncommunicativeMethodName: Smelly#x has the name 'x'\n"
        );
    }
}
