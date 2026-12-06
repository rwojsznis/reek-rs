//! A method that calls `respond_to?`.
//!
//! ref: lib/reek/smell_detectors/manual_dispatch.rb

use super::prelude::*;

/// ref: manual_dispatch.rb#MESSAGE
const MESSAGE: &str = "manually dispatches method call";

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "ManualDispatch",
    contexts: super::DEF_CONTEXTS,
    extra_defaults: defaults,
    sniff,
};

/// ref: manual_dispatch.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let lines: Vec<u32> = s
        .context()
        .local_nodes(&[Kind::Send], &[])
        .into_iter()
        .filter(|node| node.name() == "respond_to?")
        .map(Node::line)
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    vec![s.smell_warning(lines, MESSAGE, Vec::new())]
}

#[cfg(test)]
mod tests {
    use super::super::test_support::smells;
    use super::*;

    /// ref: spec/reek/smell_detectors/manual_dispatch_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo(charlie)
          true if charlie.respond_to?(:to_a)
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "ManualDispatch");
        assert_eq!(w.lines, vec![4]);
        assert_eq!(w.context, "Alfa#bravo");
        assert_eq!(w.message, "manually dispatches method call");
        assert_eq!(w.source, "string");
        assert_eq!(w.parameters, vec![]);
    }

    /// ref: spec/reek/smell_detectors/manual_dispatch_spec.rb:23
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo(charlie)
          true if charlie.respond_to?(:to_a)
        end

        def delta(echo)
          true if echo.respond_to?(:to_a)
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].lines, vec![4]);
        assert_eq!(found[0].context, "Alfa#bravo");
        assert_eq!(found[1].lines, vec![8]);
        assert_eq!(found[1].context, "Alfa#delta");
    }

    /// ref: spec/reek/smell_detectors/manual_dispatch_spec.rb:41
    #[test]
    fn reports_respond_to_on_implicit_self() {
        let src = "
      class Alfa
        def bravo
          charlie if respond_to?(:delta)
        end
      end
";
        assert_eq!(smells(&DETECTOR, src).len(), 1);
    }

    /// ref: spec/reek/smell_detectors/manual_dispatch_spec.rb:53
    #[test]
    fn reports_manual_dispatch_within_a_conditional() {
        let src = "
      class Alfa
        def bravo
          charlie.respond_to?(:delta) && charlie.echo
        end
      end
";
        assert_eq!(smells(&DETECTOR, src).len(), 1);
    }

    /// ref: spec/reek/smell_detectors/manual_dispatch_spec.rb:65
    #[test]
    fn reports_occurrences_in_one_method_as_one_warning() {
        let src = "
      class Alfa
        def bravo(charlie, delta)
          return true if charlie.respond_to?(:to_a)
          true if delta.respond_to?(:to_a)
        end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![4, 5]);
        assert_eq!(found[0].context, "Alfa#bravo");
    }

    #[test]
    fn ignores_safe_navigation() {
        assert_eq!(
            smells(&DETECTOR, "def a(b); b&.respond_to?(:c); end"),
            vec![]
        );
    }
}
