//! The places a parameter decides the execution path in one node, and in the
//! conditionals nested below it.
//!
//! ref: lib/reek/smell_detectors/control_parameter_helpers/control_parameter_finder.rb

use super::call_in_condition_finder::CallInConditionFinder;
use crate::ast::{Kind, Node};
use std::cell::OnceCell;

/// ref: control_parameter_finder.rb#CONDITIONAL_NODE_TYPES
const CONDITIONAL_NODE_TYPES: &[Kind] = &[Kind::If, Kind::Case, Kind::And, Kind::Or];

/// ref: control_parameter_finder.rb
#[derive(Debug)]
pub(super) struct ControlParameterFinder<'a, 'p> {
    node: &'a Node,
    parameter: &'p str,
    nested_finders: OnceCell<Vec<ControlParameterFinder<'a, 'p>>>,
}

impl<'a, 'p> ControlParameterFinder<'a, 'p> {
    pub(super) fn new(node: &'a Node, parameter: &'p str) -> Self {
        ControlParameterFinder {
            node,
            parameter,
            nested_finders: OnceCell::new(),
        }
    }

    /// The nodes where the parameter is used for control flow.
    ///
    /// ref: control_parameter_finder.rb#find_matches
    pub(super) fn find_matches(&self) -> Vec<&'a Node> {
        if self.legitimate_uses() {
            return Vec::new();
        }
        let mut out: Vec<&'a Node> = self
            .nested_finders()
            .iter()
            .flat_map(ControlParameterFinder::find_matches)
            .collect();
        out.extend(self.uses_of_param_in_condition());
        out
    }

    /// Whether the parameter is used other than for control flow.
    ///
    /// ref: control_parameter_finder.rb#legitimate_uses?
    pub(super) fn legitimate_uses(&self) -> bool {
        if CallInConditionFinder::new(self.node, self.parameter).uses_param_in_call_in_condition() {
            return true;
        }
        if self.parameter_used_in_body() {
            return true;
        }
        self.nested_finders()
            .iter()
            .any(ControlParameterFinder::legitimate_uses)
    }

    /// ref: control_parameter_finder.rb#parameter_used_in_body?
    fn parameter_used_in_body(&self) -> bool {
        self.node
            .body_nodes(&[Kind::Lvar], CONDITIONAL_NODE_TYPES)
            .iter()
            .any(|lvar_node| lvar_node.name() == self.parameter)
    }

    /// ref: control_parameter_finder.rb#nested_finders
    fn nested_finders(&self) -> &[ControlParameterFinder<'a, 'p>] {
        self.nested_finders.get_or_init(|| {
            self.conditional_nodes()
                .into_iter()
                .map(|node| ControlParameterFinder::new(node, self.parameter))
                .collect()
        })
    }

    /// ref: control_parameter_finder.rb#uses_of_param_in_condition
    fn uses_of_param_in_condition(&self) -> Vec<&'a Node> {
        let Some(condition) = self.node.condition() else {
            return Vec::new();
        };
        condition
            .each_node(&[Kind::Lvar], &[])
            .into_iter()
            .filter(|inner| inner.name() == self.parameter)
            .collect()
    }

    /// The conditionals right below this node.
    ///
    /// ref: control_parameter_finder.rb#conditional_nodes
    fn conditional_nodes(&self) -> Vec<&'a Node> {
        self.node.body_nodes(CONDITIONAL_NODE_TYPES, &[])
    }
}
