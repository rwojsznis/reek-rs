//! Uses of a parameter in a method call inside a condition, such as
//! `if charlie(bravo)` or `if bravo.charlie?`. Such uses are legitimate.
//!
//! ref: lib/reek/smell_detectors/control_parameter_helpers/call_in_condition_finder.rb

use crate::ast::{Kind, Node};

/// ref: call_in_condition_finder.rb#COMPARISON_METHOD_NAMES
const COMPARISON_METHOD_NAMES: &[&str] = &["==", "!=", "=~"];

/// ref: call_in_condition_finder.rb
#[derive(Debug)]
pub(super) struct CallInConditionFinder<'a, 'p> {
    node: &'a Node,
    parameter: &'p str,
}

impl<'a, 'p> CallInConditionFinder<'a, 'p> {
    pub(super) fn new(node: &'a Node, parameter: &'p str) -> Self {
        CallInConditionFinder { node, parameter }
    }

    /// ref: call_in_condition_finder.rb#uses_param_in_call_in_condition?
    pub(super) fn uses_param_in_call_in_condition(&self) -> bool {
        let Some(condition) = self.node.condition() else {
            return false;
        };
        condition
            .each_node(&[Kind::Send], &[])
            .into_iter()
            .any(|inner| self.regular_call_involving_param(inner))
    }

    /// ref: call_in_condition_finder.rb#regular_call_involving_param?
    fn regular_call_involving_param(&self, call_node: &Node) -> bool {
        self.call_involving_param(call_node) && !comparison_call(call_node)
    }

    /// ref: call_in_condition_finder.rb#call_involving_param?
    fn call_involving_param(&self, call_node: &Node) -> bool {
        call_node
            .each_node(&[Kind::Lvar], &[])
            .iter()
            .any(|n| n.name() == self.parameter)
    }
}

/// ref: call_in_condition_finder.rb#comparison_call?
fn comparison_call(call_node: &Node) -> bool {
    COMPARISON_METHOD_NAMES.contains(&&*call_node.name())
}
