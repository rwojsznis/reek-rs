//! The XML report, in Checkstyle's format.
//!
//! ref: report/xml_report.rb. The gem builds a REXML document and writes it
//! with `indent: 2`; this writes the same bytes directly.

use super::{Examined, smells};
use crate::smell_warning::SmellWarning;

/// ref: xml_report.rb#show. File names are absolute: `File.realpath`.
pub fn render(examined: &[Examined]) -> String {
    render_with(examined, |name| {
        std::fs::canonicalize(name).map_or_else(|_| name.to_string(), |p| p.display().to_string())
    })
}

/// `render` with the `File.realpath` step given, so tests need no files.
///
/// The gem raises when the source is not a file (`STDIN`); this prints the
/// origin as it is instead.
fn render_with(examined: &[Examined], realpath: impl Fn(&str) -> String) -> String {
    // ref: xml_report.rb#checkstyle — `smells.group_by(&:source)`, groups in
    // order of first appearance.
    let mut files: Vec<(&str, Vec<&SmellWarning>)> = Vec::new();
    for warning in smells(examined) {
        match files
            .iter_mut()
            .find(|(source, _)| *source == warning.source)
        {
            Some((_, list)) => list.push(warning),
            None => files.push((&warning.source, vec![warning])),
        }
    }
    let mut out = String::from("<?xml version='1.0'?>\n");
    if files.is_empty() {
        out.push_str("<checkstyle/>\n");
        return out;
    }
    out.push_str("<checkstyle>\n");
    for (source, warnings) in files {
        out.push_str(&format!("  <file name='{}'>\n", escape(&realpath(source))));
        for warning in warnings {
            for line in &warning.lines {
                out.push_str(&format!(
                    "    <error column='0' line='{line}' message='{}' severity='warning' source='{}'/>\n",
                    escape(&warning.message),
                    escape(&warning.smell_type)
                ));
            }
        }
        out.push_str("  </file>\n");
    }
    out.push_str("</checkstyle>\n");
    out
}

/// An attribute value as REXML writes it between single quotes.
///
/// ref: rexml/text.rb#normalize, rexml/attribute.rb#to_string
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::warning;

    fn smelly_file() -> Vec<SmellWarning> {
        let mut a = warning(
            "UncommunicativeMethodName",
            "Smelly#x",
            "has the name 'x'",
            &[4],
        );
        let mut b = warning(
            "UncommunicativeVariableName",
            "Smelly#x",
            "has the variable name 'y'",
            &[5],
        );
        a.source = "samples/smelly_source/smelly.rb".into();
        b.source = a.source.clone();
        vec![a, b]
    }

    #[test]
    fn prints_empty_checkstyle_for_no_smells() {
        // ref: spec/reek/report/xml_report_spec.rb:10
        assert_eq!(
            render(&[Examined::new("string", vec![])]),
            "<?xml version='1.0'?>\n<checkstyle/>\n"
        );
    }

    #[test]
    fn prints_one_error_per_line_per_file() {
        // ref: spec/reek/report/xml_report_spec.rb:18, samples/checkstyle.xml
        let out = render_with(&[Examined::new("smelly.rb", smelly_file())], |name| {
            format!("/abs/{name}")
        });
        assert_eq!(
            out,
            "<?xml version='1.0'?>\n\
             <checkstyle>\n\
             \x20 <file name='/abs/samples/smelly_source/smelly.rb'>\n\
             \x20   <error column='0' line='4' message='has the name &apos;x&apos;' severity='warning' source='UncommunicativeMethodName'/>\n\
             \x20   <error column='0' line='5' message='has the variable name &apos;y&apos;' severity='warning' source='UncommunicativeVariableName'/>\n\
             \x20 </file>\n\
             </checkstyle>\n"
        );
    }

    #[test]
    fn groups_by_source_and_repeats_multi_line_smells() {
        let mut a = warning("DataClump", "C", "takes parameters", &[2, 7]);
        a.source = "a.rb".into();
        let mut b = warning("NilCheck", "D#m", "performs a nil-check", &[3]);
        b.source = "b.rb".into();
        let mut c = warning("NilCheck", "C#n", "performs a nil-check", &[9]);
        c.source = "a.rb".into();
        let out = render_with(
            &[
                Examined::new("a.rb", vec![a]),
                Examined::new("b.rb", vec![b]),
                Examined::new("a.rb", vec![c]),
            ],
            str::to_string,
        );
        let names: Vec<&str> = out.lines().filter(|l| l.contains("<file")).collect();
        assert_eq!(names, ["  <file name='a.rb'>", "  <file name='b.rb'>"]);
        assert_eq!(out.matches("<error").count(), 4);
    }

    #[test]
    fn escapes_attribute_values_like_rexml() {
        assert_eq!(
            escape(r#"calls 'a < b && c > "d"' &amp;"#),
            "calls &apos;a &lt; b &amp;&amp; c &gt; &quot;d&quot;&apos; &amp;amp;"
        );
    }

    #[test]
    fn a_source_that_is_not_a_file_keeps_its_name() {
        let mut w = warning("NilCheck", "C#n", "performs a nil-check", &[1]);
        w.source = "STDIN-does-not-exist".into();
        let out = render(&[Examined::new("STDIN-does-not-exist", vec![w])]);
        assert!(out.contains("<file name='STDIN-does-not-exist'>"), "{out}");
    }
}
