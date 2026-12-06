//! The default command: examine the sources and print a report.
//!
//! ref: lib/reek/cli/command/report_command.rb

use crate::cli::examine::{Outcome, Source, examine_all};
use crate::cli::options::Options;
use crate::cli::out::{out, warn};
use reek_rs::config::AppConfiguration;
use reek_rs::detectors;
use reek_rs::examiner::examine;
use reek_rs::report::{self, Examined, Format, text};

/// Prints the report and returns the exit status: the failure code when
/// any source smells. ref: report_command.rb#execute, #result_code
pub(crate) fn execute(
    options: &Options,
    sources: &[Source],
    configuration: &AppConfiguration,
) -> i64 {
    let detectors = detectors::eligible(&options.smells_to_detect);
    let is_text = options.report_format == Format::Text;
    if is_text {
        out!("{}", text::progress_header(sources.len(), &options.text));
    }
    let outcomes = examine_all(
        sources,
        |source| {
            let directive = configuration.directive_for(&source.origin);
            source
                .read()
                .and_then(|code| examine(&code, &source.origin, &directive, &detectors))
        },
        |_, outcome| {
            log_error(outcome);
            if is_text {
                let smelly = outcome.as_ref().is_ok_and(|smells| !smells.is_empty());
                out!("{}", text::progress(smelly, &options.text));
            }
        },
    );
    let examined: Vec<Examined> = sources
        .iter()
        .zip(outcomes)
        .map(|(source, outcome)| Examined::new(source.origin.clone(), outcome.unwrap_or_default()))
        .collect();
    let smells = examined.iter().any(Examined::smelly);
    let shown = if is_text {
        text::show(examined, &options.text)
    } else {
        report::render(options.report_format, &examined, &options.text)
    };
    out!("{shown}");
    if smells {
        options.failure_exit_code
    } else {
        options.success_exit_code
    }
}

/// A source that could not be examined is reported and contributes no
/// smells. ref: lib/reek/logging_error_handler.rb
fn log_error(outcome: &Outcome) {
    if let Err(error) = outcome {
        warn(&error.long_message);
    }
}
