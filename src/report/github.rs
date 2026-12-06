//! The GitHub report: one workflow command per warning, so GitHub Actions
//! annotates the line.
//!
//! ref: report/github_report.rb

use super::{Examined, smells};

/// ref: github_report.rb#show, WorkflowCommand#to_s
pub fn render(examined: &[Examined]) -> String {
    let mut out = String::new();
    for warning in smells(examined) {
        let line = warning
            .lines
            .first()
            .map_or_else(String::new, ToString::to_string);
        // ref: WorkflowCommand#message — GitHub's own escapes for a
        // command's data.
        let message = warning
            .base_message()
            .replace('%', "%25")
            .replace('\r', "%0D")
            .replace('\n', "%0A");
        out.push_str(&format!(
            "::warning file={},line={line}::{message}\n",
            warning.source
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::{simple_smells, warning};

    #[test]
    fn prints_nothing_for_no_smells() {
        // ref: spec/reek/report/github_report_spec.rb:20
        assert_eq!(render(&[Examined::new("string", vec![])]), "");
    }

    #[test]
    fn prints_smells_as_workflow_commands() {
        // ref: spec/reek/report/github_report_spec.rb:35
        assert_eq!(
            render(&[Examined::new("string", simple_smells())]),
            "::warning file=string,line=1::UncommunicativeParameterName: simple has the parameter name 'a'\n\
             ::warning file=string,line=1::UtilityFunction: simple doesn't depend on instance state (maybe move it to another class?)\n"
        );
    }

    #[test]
    fn escapes_percent_and_line_breaks_and_uses_the_first_line() {
        let w = warning(
            "DuplicateMethodCall",
            "C#m",
            "calls 'x % y\r\n' 2 times",
            &[7, 3],
        );
        assert_eq!(
            render(&[Examined::new("string", vec![w])]),
            "::warning file=string,line=7::DuplicateMethodCall: C#m calls 'x %25 y%0D%0A' 2 times\n"
        );
    }
}
