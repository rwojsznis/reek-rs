//! The command line: the flags, the source locator, the two commands, the
//! exit codes and the printing macros.
//!
//! ref: lib/reek/cli/application.rb

pub(crate) mod commands;
pub(crate) mod examine;
pub(crate) mod locator;
pub(crate) mod options;
pub(crate) mod out;
pub(crate) mod status;

use crate::cli::examine::Source;
use crate::cli::locator::SourceLocator;
use crate::cli::options::{Options, Parsed};
use crate::cli::out::{errln, out, outln};
use reek_rs::config::AppConfiguration;
use reek_rs::detectors::ALL;
use reek_rs::smell_warning::documentation_link;
use reek_rs::source::IO_IDENTIFIER;
use std::io::{IsTerminal, Read};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

/// The release version, from the Git tag in a release build.
const VERSION: &str = match option_env!("REEK_RS_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Runs the command line and returns the process exit code.
pub(crate) fn run() -> ExitCode {
    let stdout_tty = std::io::stdout().is_terminal();
    let status = match options::parse(std::env::args_os().skip(1), stdout_tty) {
        // ref: application.rb#configure_options
        Err(message) => {
            errln!("Error: {message}");
            status::DEFAULT_ERROR_EXIT_CODE
        }
        Ok(Parsed::Help) => {
            out!("{}", options::help());
            status::DEFAULT_SUCCESS_EXIT_CODE
        }
        Ok(Parsed::List) => {
            out!("{}", list());
            status::DEFAULT_SUCCESS_EXIT_CODE
        }
        Ok(Parsed::Version) => {
            outln!("reek-rs {VERSION}");
            status::DEFAULT_SUCCESS_EXIT_CODE
        }
        Ok(Parsed::Run(options)) => application(*options, std::io::stdin().is_terminal()),
    };
    if out::write_failed() {
        return status::exit_code(status::DEFAULT_ERROR_EXIT_CODE);
    }
    status::exit_code(status)
}

/// `--list`. ref: options.rb#set_utility_options
fn list() -> String {
    let mut text = String::from("All available smell detectors:\n\n");
    for detector in ALL {
        text.push_str(detector.smell_type);
        text.push('\n');
    }
    text.push_str(&format!(
        "\nCheck out {} for a details on each detector\n",
        documentation_link("Code Smells")
    ));
    text
}

/// ref: application.rb#initialize, #execute
fn application(mut options: Options, stdin_tty: bool) -> i64 {
    let cwd = match std::env::current_dir() {
        Ok(dir) => dir,
        Err(e) => {
            errln!("Error: cannot read the working directory: {e}");
            return status::DEFAULT_ERROR_EXIT_CODE;
        }
    };
    let home = std::env::home_dir();
    // ref: application.rb#configure_app_configuration
    let configuration =
        match AppConfiguration::load(options.config_file.as_deref(), &cwd, home.as_deref()) {
            Ok(configuration) => configuration,
            Err(error) => {
                errln!("Error: {error}");
                return status::DEFAULT_ERROR_EXIT_CODE;
            }
        };
    let sources = match sources(&mut options, &configuration, stdin_tty) {
        Ok(sources) => sources,
        Err(message) => {
            errln!("Error: {message}");
            return status::DEFAULT_ERROR_EXIT_CODE;
        }
    };
    if options.show_configuration_path {
        show_configuration_path(&configuration, &cwd);
    }
    examine::install_pool();
    if options.generate_todo_list {
        commands::todo::execute(&options, &sources)
    } else {
        commands::report::execute(&options, &sources, &configuration)
    }
}

/// The paths given, else standard input when something is piped in, else
/// the working directory.
///
/// ref: application.rb#sources
fn sources(
    options: &mut Options,
    configuration: &AppConfiguration,
    stdin_tty: bool,
) -> Result<Vec<Source>, String> {
    if !options.paths.is_empty() {
        return Ok(locate(
            &options.paths,
            configuration,
            options.force_exclusion,
        ));
    }
    if stdin_tty {
        return Ok(locate(
            &[PathBuf::from(".")],
            configuration,
            options.force_exclusion,
        ));
    }
    // ref: application.rb#disable_progress_output_unless_verbose
    if !options.text.show_empty {
        options.text.progress = false;
    }
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read standard input: {e}"))?;
    let origin = options
        .stdin_filename
        .clone()
        .unwrap_or_else(|| IO_IDENTIFIER.to_string());
    Ok(vec![Source::piped(origin, bytes)])
}

fn locate(
    paths: &[PathBuf],
    configuration: &AppConfiguration,
    force_exclusion: bool,
) -> Vec<Source> {
    let excluded = |path: &Path| configuration.path_excluded(path);
    SourceLocator::new(paths, &excluded, force_exclusion)
        .sources(&mut |message| errln!("{message}"))
        .into_iter()
        .map(Source::file)
        .collect()
}

/// ref: application.rb#show_configuration_path
fn show_configuration_path(configuration: &AppConfiguration, cwd: &Path) {
    match configuration.path() {
        Some(path) => {
            let shown = std::fs::canonicalize(path).map_or_else(
                |_| path.to_path_buf(),
                |real| relative_path_from(&real, cwd),
            );
            outln!("Using '{}' as configuration file.", shown.display());
        }
        None => outln!("Not using any configuration file."),
    }
}

/// `Pathname#relative_path_from` for two absolute, normalised paths.
fn relative_path_from(path: &Path, base: &Path) -> PathBuf {
    let path: Vec<Component> = path.components().collect();
    let base: Vec<Component> = base.components().collect();
    let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
    let mut relative = PathBuf::new();
    for _ in common..base.len() {
        relative.push("..");
    }
    for component in &path[common..] {
        relative.push(component);
    }
    if relative.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        relative
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_falls_back_to_the_cargo_package_version() {
        assert_eq!(
            VERSION,
            option_env!("REEK_RS_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn lists_every_detector() {
        // ref: features/command_line_interface/options.feature:83
        let text = list();
        assert!(
            text.starts_with("All available smell detectors:\n\nAttribute\nBooleanParameter\n")
        );
        assert!(text.ends_with(
            "UtilityFunction\n\nCheck out https://github.com/troessner/reek/blob/v6.6.0/docs/Code-Smells.md for a details on each detector\n"
        ));
        assert_eq!(text.lines().count(), 29 + 4);
    }

    #[test]
    fn relative_paths_climb_with_dot_dot() {
        let rel = |p: &str, b: &str| {
            relative_path_from(Path::new(p), Path::new(b))
                .display()
                .to_string()
        };
        assert_eq!(rel("/a/b/.reek.yml", "/a/b"), ".reek.yml");
        assert_eq!(rel("/a/.reek.yml", "/a/b/c"), "../../.reek.yml");
        assert_eq!(rel("/x/y.reek", "/a"), "../x/y.reek");
        assert_eq!(rel("/a", "/a"), ".");
    }
}
