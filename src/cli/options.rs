//! The command line flags.
//!
//! ref: lib/reek/cli/options.rb
//!
//! The gem uses Ruby's OptionParser; this uses clap, set up to accept what
//! OptionParser accepts: flags after paths, unique prefixes of long flags
//! (`--no-line` for `--no-line-numbers`), unique prefixes of `--format` and
//! `--sort-by` values (`-f j`), the last of `--x`/`--no-x` winning, and a
//! value that starts with `-` (`--success-exit-code -1`).

use crate::cli::status;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgMatches, CommandFactory, FromArgMatches, Parser};
use reek_rs::report::Format;
use reek_rs::report::text::{LocationFormat, TextOptions};
use reek_rs::smell_warning::documentation_link;
use std::ffi::OsString;
use std::path::PathBuf;

/// The flags as clap reads them. `Options` is what the rest of the CLI uses.
#[derive(Parser, Debug)]
#[command(
    name = "reek-rs",
    disable_help_flag = true,
    disable_version_flag = true,
    args_override_self = true,
    infer_long_args = true
)]
struct Args {
    #[arg(
        short = 'c',
        long = "config",
        value_name = "FILE",
        allow_hyphen_values = true
    )]
    config: Option<PathBuf>,
    #[arg(long = "smell", value_name = "SMELL", allow_hyphen_values = true)]
    smell: Vec<String>,
    #[arg(
        long = "stdin-filename",
        value_name = "FILE",
        allow_hyphen_values = true
    )]
    stdin_filename: Option<String>,

    #[arg(short = 't', long = "todo")]
    todo: bool,

    #[arg(short = 'f', long = "format", value_name = "FORMAT", value_parser = parse_format, allow_hyphen_values = true)]
    format: Option<Format>,

    #[arg(long = "color", overrides_with = "no_color")]
    color: bool,
    #[arg(long = "no-color", overrides_with = "color")]
    no_color: bool,
    #[arg(
        short = 'V',
        long = "empty-headings",
        overrides_with = "no_empty_headings"
    )]
    empty_headings: bool,
    #[arg(long = "no-empty-headings", overrides_with = "empty_headings")]
    no_empty_headings: bool,
    #[arg(
        short = 'U',
        long = "documentation",
        overrides_with = "no_documentation"
    )]
    documentation: bool,
    #[arg(long = "no-documentation", overrides_with = "documentation")]
    no_documentation: bool,
    #[arg(
        long = "show-configuration-path",
        overrides_with = "no_show_configuration_path"
    )]
    show_configuration_path: bool,
    #[arg(
        long = "no-show-configuration-path",
        overrides_with = "show_configuration_path"
    )]
    no_show_configuration_path: bool,
    // `-n`, `--no-line-numbers` and `-s` all set the one location format.
    #[arg(short = 'n', long = "line-numbers", overrides_with_all = ["no_line_numbers", "single_line"])]
    line_numbers: bool,
    #[arg(long = "no-line-numbers", overrides_with_all = ["line_numbers", "single_line"])]
    no_line_numbers: bool,
    #[arg(short = 's', long = "single-line", overrides_with_all = ["line_numbers", "no_line_numbers"])]
    single_line: bool,
    #[arg(short = 'P', long = "progress", overrides_with = "no_progress")]
    progress: bool,
    #[arg(long = "no-progress", overrides_with = "progress")]
    no_progress: bool,
    #[arg(long = "sort-by", value_name = "SORTING", value_parser = parse_sorting, allow_hyphen_values = true)]
    sort_by: Option<bool>,
    #[arg(long = "force-exclusion")]
    force_exclusion: bool,

    #[arg(long = "success-exit-code", value_name = "CODE", value_parser = parse_exit_code, allow_hyphen_values = true)]
    success_exit_code: Option<i64>,
    #[arg(long = "failure-exit-code", value_name = "CODE", value_parser = parse_exit_code, allow_hyphen_values = true)]
    failure_exit_code: Option<i64>,

    #[arg(short = 'h', long = "help")]
    help: bool,
    #[arg(short = 'l', long = "list")]
    list: bool,
    #[arg(short = 'v', long = "version")]
    version: bool,

    #[arg(value_name = "FILES")]
    paths: Vec<PathBuf>,
}

/// What the command line asks for.
#[derive(Debug)]
pub(crate) enum Parsed {
    Run(Box<Options>),
    Help,
    List,
    Version,
}

/// The settings a run uses, defaults resolved. ref: cli/options.rb
#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub(crate) config_file: Option<PathBuf>,
    pub(crate) smells_to_detect: Vec<String>,
    pub(crate) stdin_filename: Option<String>,
    pub(crate) generate_todo_list: bool,
    pub(crate) report_format: Format,
    /// Colour, locations, links, headings, progress and sorting.
    pub(crate) text: TextOptions,
    pub(crate) show_configuration_path: bool,
    pub(crate) force_exclusion: bool,
    pub(crate) success_exit_code: i64,
    pub(crate) failure_exit_code: i64,
    /// What is left after the flags: the paths to examine.
    pub(crate) paths: Vec<PathBuf>,
}

/// Parses `argv` (without the program name).
///
/// `stdout_tty` is whether stdout is a terminal: colour and progress are on
/// by default only there. ref: options.rb#tty_output?
///
/// # Errors
///
/// The message to print after `Error: `, in OptionParser's words where the
/// gem has them.
pub(crate) fn parse<I, T>(argv: I, stdout_tty: bool) -> Result<Parsed, String>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let command = Args::command();
    let command_line: Vec<OsString> = std::iter::once(OsString::from("reek-rs"))
        .chain(argv.into_iter().map(Into::into))
        .collect();
    let matches = command
        .clone()
        .try_get_matches_from(&command_line)
        .map_err(|e| describe(&e, &command))?;
    let flags = Args::from_arg_matches(&matches).map_err(|e| describe(&e, &command))?;
    // OptionParser runs `-h`, `-l` and `-v` as it meets them and exits, so
    // the first one given wins.
    let utility = [
        ("help", Parsed::Help),
        ("list", Parsed::List),
        ("version", Parsed::Version),
    ]
    .into_iter()
    .filter(|(id, _)| matches.get_flag(id))
    .min_by_key(|(id, _)| first_index(&matches, id));
    if let Some((_, parsed)) = utility {
        return Ok(parsed);
    }
    Ok(Parsed::Run(Box::new(flags.resolve(stdout_tty))))
}

fn first_index(matches: &ArgMatches, id: &str) -> usize {
    matches.index_of(id).unwrap_or(usize::MAX)
}

impl Args {
    /// ref: options.rb#initialize for the defaults.
    fn resolve(self, stdout_tty: bool) -> Options {
        let location = if self.single_line {
            LocationFormat::SingleLine
        } else if self.no_line_numbers {
            LocationFormat::Plain
        } else {
            LocationFormat::Numbers
        };
        let text = TextOptions {
            colored: pick(self.color, self.no_color, stdout_tty),
            location,
            show_links: !self.no_documentation,
            show_empty: self.empty_headings,
            progress: pick(self.progress, self.no_progress, stdout_tty),
            sort_by_smelliness: self.sort_by.unwrap_or(false),
        };
        Options {
            config_file: self.config,
            smells_to_detect: self.smell,
            stdin_filename: self.stdin_filename,
            generate_todo_list: self.todo,
            report_format: self.format.unwrap_or(Format::Text),
            text,
            show_configuration_path: self.show_configuration_path,
            force_exclusion: self.force_exclusion,
            success_exit_code: self
                .success_exit_code
                .unwrap_or(status::DEFAULT_SUCCESS_EXIT_CODE),
            failure_exit_code: self
                .failure_exit_code
                .unwrap_or(status::DEFAULT_FAILURE_EXIT_CODE),
            paths: self.paths,
        }
    }
}

/// A `--[no-]x` pair: the one given last, else the default.
fn pick(on: bool, off: bool, default: bool) -> bool {
    if on {
        true
    } else if off {
        false
    } else {
        default
    }
}

/// OptionParser's completion of an enumerated value: an exact name, else
/// the one name it is a prefix of.
fn complete<T: Copy>(value: &str, candidates: &[(&str, T)]) -> Result<T, String> {
    if let Some((_, v)) = candidates.iter().find(|(name, _)| *name == value) {
        return Ok(*v);
    }
    let mut found = candidates
        .iter()
        .filter(|(name, _)| name.starts_with(value));
    match (found.next(), found.next()) {
        (Some((_, v)), None) => Ok(*v),
        (Some(_), Some(_)) => Err("ambiguous".to_string()),
        _ => Err("invalid".to_string()),
    }
}

fn parse_format(value: &str) -> Result<Format, String> {
    complete(value, &Format::ALL)
}

/// `--sort-by smelliness|none`: whether to sort by smelliness.
fn parse_sorting(value: &str) -> Result<bool, String> {
    complete(value, &[("smelliness", true), ("none", false)])
}

fn parse_exit_code(value: &str) -> Result<i64, String> {
    ruby_integer(value).ok_or_else(|| format!("invalid value for Integer(): {value:?}"))
}

/// Ruby's `Integer(string)`: an optional sign, a `0b`/`0o`/`0`/`0d`/`0x`
/// prefix, and single underscores between digits; surrounding whitespace is
/// allowed.
fn ruby_integer(text: &str) -> Option<i64> {
    let trimmed = text.trim_matches(|c: char| c.is_ascii_whitespace());
    let (negative, unsigned) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let lower = unsigned.to_ascii_lowercase();
    let (radix, digits) = if let Some(rest) = lower.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = lower.strip_prefix("0b") {
        (2, rest)
    } else if let Some(rest) = lower.strip_prefix("0o") {
        (8, rest)
    } else if let Some(rest) = lower.strip_prefix("0d") {
        (10, rest)
    } else if lower.len() > 1 && lower.starts_with('0') {
        (8, &lower[1..])
    } else {
        (10, lower.as_str())
    };
    let underscores_ok =
        !digits.starts_with('_') && !digits.ends_with('_') && !digits.contains("__");
    if digits.is_empty() || !underscores_ok {
        return None;
    }
    let magnitude = i64::from_str_radix(&digits.replace('_', ""), radix).ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// A clap error in OptionParser's words.
fn describe(error: &clap::Error, command: &clap::Command) -> String {
    let context = |kind| match error.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        _ => None,
    };
    // `--format <FORMAT>` → `--format`
    let flag = context(ContextKind::InvalidArg)
        .and_then(|a| a.split_whitespace().next().map(str::to_string))
        .unwrap_or_default();
    match error.kind() {
        ErrorKind::UnknownArgument => {
            if ambiguous(&flag, command) {
                format!("ambiguous option: {flag}")
            } else {
                format!("invalid option: {flag}")
            }
        }
        ErrorKind::ValueValidation => {
            let value = context(ContextKind::InvalidValue).unwrap_or_default();
            format!("invalid argument: {flag} {value}")
        }
        // clap reports a value that is missing as an empty invalid one.
        ErrorKind::InvalidValue => match context(ContextKind::InvalidValue) {
            Some(value) if !value.is_empty() => format!("invalid argument: {flag} {value}"),
            _ => format!("missing argument: {flag}"),
        },
        ErrorKind::TooManyValues | ErrorKind::NoEquals => {
            match context(ContextKind::InvalidValue) {
                Some(value) => format!("needless argument: {flag}={value}"),
                None => format!("needless argument: {flag}"),
            }
        }
        _ => error
            .to_string()
            .lines()
            .next()
            .unwrap_or_default()
            .trim_start_matches("error: ")
            .to_string(),
    }
}

/// Whether `--x` is a prefix of more than one long flag.
fn ambiguous(flag: &str, command: &clap::Command) -> bool {
    let Some(prefix) = flag.strip_prefix("--") else {
        return false;
    };
    let prefix = prefix.split('=').next().unwrap_or_default();
    !prefix.is_empty()
        && command
            .get_arguments()
            .filter_map(clap::Arg::get_long)
            .filter(|long| long.starts_with(prefix))
            .count()
            > 1
}

/// `--help`, laid out as the gem's OptionParser lays it out.
///
/// ref: options.rb#set_banner and each `parser.on`
pub(crate) fn help() -> String {
    let name = "reek-rs";
    let smells = documentation_link("Code Smells");
    format!(
        "Usage: {name} [options] [files]

Examples:

{name} lib/*.rb
{name} -s lib
cat my_class.rb | {name}

See https://github.com/troessner/reek for detailed help.

Configuration:
    -c, --config FILE                Read configuration options from FILE
        --smell SMELL                Only look for a specific smell.
                                     Call it like this: {name} --smell MissingSafeMethod source.rb
                                     Check out {smells} for a list of smells
        --stdin-filename FILE        When passing code in via pipe, assume this filename when checking file or directory rules in the config.

Generate a todo list:
    -t, --todo                       Generate a todo list

Report format:
    -f, --format FORMAT              Report smells in the given format:
                                       html
                                       text (default)
                                       yaml
                                       json
                                       xml
                                       github

Text format options:
        --[no-]color                 Use colors for the output (default: true)
    -V, --[no-]empty-headings        Show headings for smell-free source files (default: false)
    -U, --[no-]documentation         Show link to related documentation page for each smell (default: true)
        --[no-]show-configuration-path
                                     Show which configuration file Reek is using (default: false)
    -n, --[no-]line-numbers          Show line numbers in the output (default: true)
    -s, --single-line                Show location in editor-compatible single-line-per-smell format
    -P, --[no-]progress              Show progress of each source as it is examined (default: true)
        --sort-by SORTING            Sort reported files by the given criterium:
                                       smelliness (\"smelliest\" files first)
                                       none (default - output in processing order)
        --force-exclusion            Force excluding files specified in the configuration `exclude_paths`
                                       even if they are explicitly passed as arguments

Exit codes:
        --success-exit-code CODE     The exit code when no smells are found (default: {success})
        --failure-exit-code CODE     The exit code when smells are found (default: {failure})

Utility options:
    -h, --help                       Show this message
    -l, --list                       List all available smell detectors
    -v, --version                    Show version
",
        success = status::DEFAULT_SUCCESS_EXIT_CODE,
        failure = status::DEFAULT_FAILURE_EXIT_CODE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Options {
        match parse(args.iter().copied(), false) {
            Ok(Parsed::Run(options)) => *options,
            other => panic!("{args:?} gave {other:?}"),
        }
    }

    fn error(args: &[&str]) -> String {
        match parse(args.iter().copied(), false) {
            Err(message) => message,
            other => panic!("{args:?} gave {other:?}"),
        }
    }

    /// clap's own consistency check: a short flag claimed twice, an
    /// `overrides_with` naming no argument.
    #[test]
    fn the_command_is_well_formed() {
        Args::command().debug_assert();
    }

    #[test]
    fn defaults() {
        // ref: spec/reek/cli/options_spec.rb:9
        let o = run(&[]);
        assert_eq!(o.report_format, Format::Text);
        assert_eq!(o.text.location, LocationFormat::Numbers);
        assert!(o.text.show_links);
        assert!(!o.text.show_empty);
        assert!(!o.force_exclusion);
        assert!(!o.generate_todo_list);
        assert_eq!((o.success_exit_code, o.failure_exit_code), (0, 2));
    }

    #[test]
    fn colour_and_progress_follow_the_terminal() {
        // ref: spec/reek/cli/options_spec.rb:18
        let Ok(Parsed::Run(tty)) = parse(Vec::<&str>::new(), true) else {
            panic!()
        };
        assert!(tty.text.colored && tty.text.progress);
        let piped = run(&[]);
        assert!(!piped.text.colored && !piped.text.progress);
        let forced = run(&["--color", "-P"]);
        assert!(forced.text.colored && forced.text.progress);
        let Ok(Parsed::Run(off)) = parse(["--no-color", "--no-progress"], true) else {
            panic!()
        };
        assert!(!off.text.colored && !off.text.progress);
    }

    #[test]
    fn the_last_of_a_pair_wins() {
        // ref: features/reports/reports.feature:97
        assert!(!run(&["-V", "--no-empty-headings"]).text.show_empty);
        assert!(run(&["--no-empty-headings", "-V"]).text.show_empty);
        assert!(!run(&["-U", "--no-documentation"]).text.show_links);
        assert!(run(&["--no-documentation", "-U"]).text.show_links);
        assert!(
            run(&["--no-show-configuration-path", "--show-configuration-path"])
                .show_configuration_path
        );
    }

    #[test]
    fn location_format_is_the_last_given() {
        // ref: features/reports/reports.feature:108..163
        let loc = |args: &[&str]| run(args).text.location;
        assert_eq!(loc(&["--no-line-numbers"]), LocationFormat::Plain);
        assert_eq!(
            loc(&["--no-line-numbers", "--line-numbers"]),
            LocationFormat::Numbers
        );
        assert_eq!(loc(&["--no-line-numbers", "-n"]), LocationFormat::Numbers);
        assert_eq!(loc(&["-s"]), LocationFormat::SingleLine);
        assert_eq!(loc(&["-ns"]), LocationFormat::SingleLine);
        assert_eq!(loc(&["-sn"]), LocationFormat::Numbers);
        assert_eq!(loc(&["-s", "--no-line-numbers"]), LocationFormat::Plain);
        assert_eq!(loc(&["-s", "-V"]), LocationFormat::SingleLine);
    }

    #[test]
    fn flags_may_follow_paths() {
        let o = run(&["a.rb", "-V", "lib", "--", "-x.rb"]);
        assert!(o.text.show_empty);
        assert_eq!(
            o.paths,
            [
                PathBuf::from("a.rb"),
                PathBuf::from("lib"),
                PathBuf::from("-x.rb")
            ]
        );
    }

    #[test]
    fn values_complete_like_option_parser() {
        // ref: features/reports/reports.feature:40, :61
        assert_eq!(run(&["-f", "y"]).report_format, Format::Yaml);
        assert_eq!(run(&["-fj"]).report_format, Format::Json);
        assert_eq!(run(&["--format=github"]).report_format, Format::Github);
        assert_eq!(run(&["--format", "x"]).report_format, Format::Xml);
        assert!(run(&["--sort-by", "s"]).text.sort_by_smelliness);
        assert!(!run(&["--sort-by", "n"]).text.sort_by_smelliness);
        assert!(
            !run(&["--sort-by", "smelliness", "--sort-by", "none"])
                .text
                .sort_by_smelliness
        );
        assert_eq!(error(&["-f", "foo"]), "invalid argument: --format foo");
        assert_eq!(error(&["--sort-by", "x"]), "invalid argument: --sort-by x");
    }

    #[test]
    fn long_flags_may_be_abbreviated() {
        assert!(run(&["--empty"]).text.show_empty);
        assert_eq!(run(&["--no-line"]).text.location, LocationFormat::Plain);
        assert_eq!(run(&["--form", "json"]).report_format, Format::Json);
        assert_eq!(error(&["--no"]), "ambiguous option: --no");
    }

    #[test]
    fn unknown_options_use_option_parsers_words() {
        // ref: features/command_line_interface/options.feature:6
        assert_eq!(
            error(&["--no-such-option"]),
            "invalid option: --no-such-option"
        );
        // ref: spec/reek/cli/options_spec.rb:45
        assert_eq!(error(&["-z"]), "invalid option: -z");
        // Plain switches have no `--no-` form.
        assert_eq!(error(&["--no-todo"]), "invalid option: --no-todo");
        assert_eq!(error(&["-c"]), "missing argument: --config");
        assert_eq!(error(&["--todo=x"]), "needless argument: --todo=x");
    }

    #[test]
    fn smells_accumulate() {
        let o = run(&["--smell", "A", "--smell=B"]);
        assert_eq!(o.smells_to_detect, ["A", "B"]);
    }

    #[test]
    fn exit_codes_parse_as_ruby_integers() {
        // ref: features/command_line_interface/options.feature:16
        assert_eq!(run(&["--failure-exit-code", "23"]).failure_exit_code, 23);
        assert_eq!(run(&["--success-exit-code", "-1"]).success_exit_code, -1);
        assert_eq!(ruby_integer("0x10"), Some(16));
        assert_eq!(ruby_integer("0b11"), Some(3));
        assert_eq!(ruby_integer("010"), Some(8));
        assert_eq!(ruby_integer("0o10"), Some(8));
        assert_eq!(ruby_integer("1_0"), Some(10));
        assert_eq!(ruby_integer(" 7 "), Some(7));
        assert_eq!(ruby_integer("0"), Some(0));
        assert_eq!(ruby_integer("08"), None);
        assert_eq!(ruby_integer("1__0"), None);
        assert_eq!(ruby_integer("abc"), None);
        assert_eq!(ruby_integer(""), None);
        assert_eq!(
            error(&["--success-exit-code", "abc"]),
            "invalid argument: --success-exit-code abc"
        );
    }

    #[test]
    fn the_first_utility_flag_wins() {
        assert!(matches!(parse(["-v"], false), Ok(Parsed::Version)));
        assert!(matches!(parse(["--list", "-v"], false), Ok(Parsed::List)));
        assert!(matches!(parse(["-v", "-h"], false), Ok(Parsed::Version)));
        assert!(matches!(parse(["-h", "x.rb"], false), Ok(Parsed::Help)));
    }

    #[test]
    fn help_lists_every_long_flag() {
        let text = help();
        for arg in Args::command().get_arguments() {
            if let Some(long) = arg.get_long() {
                let positive = long.strip_prefix("no-").unwrap_or(long);
                let shown = [format!("--{long} "), format!("--[no-]{positive}")];
                assert!(
                    shown.iter().any(|s| text.contains(s.as_str())),
                    "--help does not show --{long}"
                );
            }
        }
    }
}
