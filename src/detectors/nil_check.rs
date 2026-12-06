//! A method that checks for `nil`: `x.nil?`, `x == nil`, `when nil`.
//!
//! ref: lib/reek/smell_detectors/nil_check.rb

use super::prelude::*;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "NilCheck",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: nil_check.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let lines: Vec<u32> = detect_nodes(s).iter().map(|n| n.line()).collect();
    if lines.is_empty() {
        return Vec::new();
    }
    vec![s.smell_warning(lines, "performs a nil-check", Vec::new())]
}

/// The calls that check for nil, then the `when`s that do: the lines are
/// not sorted.
///
/// ref: nil_check.rb#detect_nodes, NodeFinder#smelly_nodes
fn detect_nodes<'a>(s: &Sniff<'_, 'a>) -> Vec<&'a Node> {
    let ctx = s.context();
    let mut nodes: Vec<&'a Node> = ctx
        .local_nodes(&[Kind::Send], &[])
        .into_iter()
        .filter(|n| nil_call_node(n))
        .collect();
    nodes.extend(
        ctx.local_nodes(&[Kind::When], &[])
            .into_iter()
            .filter(|n| nil_when_node(n)),
    );
    nodes
}

/// ref: nil_check.rb NilCallNodeDetector.detect
fn nil_call_node(call: &Node) -> bool {
    nil_query(call) || nil_comparison(call)
}

/// ref: NilCallNodeDetector.nil_query?
fn nil_query(call: &Node) -> bool {
    call.name() == "nil?"
}

/// ref: NilCallNodeDetector.nil_comparison?, .comparison_call?, .involves_nil?
fn nil_comparison(call: &Node) -> bool {
    matches!(&*call.name(), "==" | "===") && call.participants().iter().any(|p| p.is(Kind::Nil))
}

/// ref: nil_check.rb NilWhenNodeDetector.detect
fn nil_when_node(node: &Node) -> bool {
    node.condition_list().iter().any(|c| c.is(Kind::Nil))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    fn lines(src: &str) -> Vec<Vec<u32>> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| w.lines)
            .collect()
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      def alfa(bravo)
        bravo.nil?
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "NilCheck");
        assert_eq!(w.lines, vec![3]);
        assert_eq!(w.context, "alfa");
        assert_eq!(w.message, "performs a nil-check");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:21
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      def alfa(bravo, charlie)
        bravo.nil?
        charlie.nil?
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![3, 4]);
        assert_eq!(found[0].context, "alfa");
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:34
    #[test]
    fn reports_nothing_without_nil_checks() {
        assert_eq!(smells(&DETECTOR, "def alfa; end"), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:39
    #[test]
    fn reports_eq_nil() {
        assert_eq!(lines("def alfa(bravo)\n  bravo == nil\nend"), [vec![2]]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:49
    #[test]
    fn reports_case_eq_nil() {
        assert_eq!(lines("def alfa(bravo)\n  bravo === nil\nend"), [vec![2]]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:59
    #[test]
    fn reports_nil_eq() {
        assert_eq!(lines("def alfa(bravo)\n  nil == bravo\nend"), [vec![2]]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:69
    #[test]
    fn reports_a_case_clause_checking_nil() {
        let src = "
      def alfa(bravo)
        case bravo
        when nil then puts \"Nil\"
        end
      end
";
        assert_eq!(lines(src), [vec![4]]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:81
    #[test]
    fn ignores_safe_navigation() {
        let src = "
      def alfa(bravo)
        bravo&.charlie
      end
";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }

    /// ref: spec/reek/smell_detectors/nil_check_spec.rb:91
    #[test]
    fn reports_all_lines_of_multiple_nil_checks() {
        let src = "
      def alfa(bravo)
        bravo.nil?
        @charlie === nil
        delta&.echo
      end
";
        assert_eq!(lines(src), [vec![3, 4]]);
    }

    #[test]
    fn calls_come_before_whens() {
        let src = "
      def alfa(bravo)
        case bravo
        when nil then 1
        end
        bravo.nil?
      end
";
        assert_eq!(lines(src), [vec![6, 4]]);
    }

    #[test]
    fn ignores_csend_and_other_comparisons() {
        let src = "def alfa(b); b&.nil?; b != nil; b.eql?(nil); end";
        assert_eq!(smells(&DETECTOR, src), vec![]);
    }
}
