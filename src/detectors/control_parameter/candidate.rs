//! One parameter and the places it controls the method's execution path.
//!
//! ref: lib/reek/smell_detectors/control_parameter_helpers/candidate.rb

use crate::ast::Node;

/// ref: candidate.rb
#[derive(Debug)]
pub(super) struct Candidate<'a> {
    parameter: String,
    occurrences: Vec<&'a Node>,
}

impl<'a> Candidate<'a> {
    pub(super) fn new(parameter: String, occurrences: Vec<&'a Node>) -> Self {
        Candidate {
            parameter,
            occurrences,
        }
    }

    /// ref: candidate.rb#smells?
    pub(super) fn smells(&self) -> bool {
        !self.occurrences.is_empty()
    }

    /// ref: candidate.rb#lines
    pub(super) fn lines(&self) -> Vec<u32> {
        self.occurrences.iter().map(|n| n.line()).collect()
    }

    /// ref: candidate.rb#name
    pub(super) fn name(&self) -> &str {
        &self.parameter
    }
}
