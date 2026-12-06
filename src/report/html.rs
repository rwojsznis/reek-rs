//! The HTML report: one page listing every warning.
//!
//! ref: report/html_report.rb, report/html_report/html_report.html.erb.
//! The page is the template's output byte for byte, with one difference:
//! values are HTML-escaped (ERB's `<%= %>` does not escape, so a message
//! with `<` in it breaks the gem's page).

use super::text::inspect_lines;
use super::{Examined, smells};

const HEAD: &str = r#"<!DOCTYPE html>
<html>
  <head>
    <meta charset='UTF-8' />
    <title>Reek Output</title>
    <style>
    * {
      -webkit-box-sizing: border-box;
      -moz-box-sizing: border-box;
      box-sizing: border-box;
    }
    body {
      background-color: #e8eef2;
      font-family: "Helvetica Neue",Helvetica,Arial,sans-serif;
      margin: 0;
    }
    #header {
      background-color: #fafbfc;
      border-bottom: 1px solid #cfdbe2;
      margin-bottom: 20px;
      padding: 20px;
      color: #444444;
    }
    h1 {
      margin: 0;
    }
    .total-warnings {
      color: #f47f7f;
    }
    #reek-smells {
      padding: 20px;
      width: 100%;
    }
    .box {
      margin-bottom: 20px;
      background-color: #ffffff;
      border: 1px solid transparent;
      border-radius: 4px;
      border-color: #cfdbe2;
      -webkit-box-shadow: 0 1px 1px rgba(0, 0, 0, 0.05);
      box-shadow: 0 1px 1px rgba(0, 0, 0, 0.05);
      border-top-width: 3px;
    }
    .smell-list {
      margin-bottom: 0px;
      padding-left: 0px;
    }
    .list-item:first-child {
      border-top-width: 0;
    }
    .list-item {
      border-width: 1px 0;
      border-radius: 0;
      position: relative;
      display: block;
      padding: 10px 15px;
      margin-bottom: -1px;
      background-color: #ffffff;
      border: 1px solid #f1f2f3;
    }
    .list-item > .content:first-child {
      margin-top: 0px;
    }
    .list-item > .content {
      overflow: hidden;
    }
    .list-item > .content > .heading {
      margin: 0 0 5px 0;
    }
    .list-item > .content > small {
      float: right;
      color: #909fa7;
      font-size: 0.8rem;
    }
    .list-item > .content > p {
      margin: 0;
      color: #656565;
    }
    </style>
  </head>
  <body>
"#;

const FOOT: &str = "
        </div>
      </div>
    </div>
  </body>
</html>
";

/// ref: html_report.rb#show (`puts ERB.new(template).result(binding)`)
pub fn render(examined: &[Examined]) -> String {
    let all: Vec<_> = smells(examined).collect();
    let mut out = String::from(HEAD);
    out.push_str(&format!(
        "    <div id=\"header\">\n      <h1>Reek Output - <span class=\"total-warnings\">{} total warnings</span></h1>\n    </div>\n",
        all.len()
    ));
    out.push_str("    <div id=\"reek-smells\">\n      <div class=\"box\">\n        <div class=\"smell-list\">\n          ");
    for smell in all {
        out.push_str(&format!(
            "\n          <div class=\"list-item\">\n            <div class=\"content\">\n              \
             <div class=\"heading\"><strong>{}</strong> {} ({})</div>\n              \
             <small class=\"text-muted pull-right\">Line {}</small>\n              <p>\n              \
             <small>{}</small>\n              </p>\n            </div>\n          </div>\n          ",
            escape(&smell.context),
            escape(&smell.message),
            escape(&smell.smell_type),
            inspect_lines(&smell.lines),
            escape(&smell.source),
        ));
    }
    out.push_str(FOOT);
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::test_support::{simple_smells, warning};

    #[test]
    fn counts_zero_warnings() {
        // ref: spec/reek/report/html_report_spec.rb:16
        let out = render(&[Examined::new("string", vec![])]);
        assert!(out.contains("<span class=\"total-warnings\">0 total warnings</span>"));
        assert!(out.ends_with(
            "        <div class=\"smell-list\">\n          \n        </div>\n      </div>\n    </div>\n  </body>\n</html>\n"
        ));
    }

    #[test]
    fn lists_each_smell_as_the_template_does() {
        let out = render(&[Examined::new("string", simple_smells())]);
        assert!(out.contains("2 total warnings"));
        assert!(out.contains(
            "        <div class=\"smell-list\">\n          \n          <div class=\"list-item\">\n            <div class=\"content\">\n              \
             <div class=\"heading\"><strong>simple</strong> has the parameter name 'a' (UncommunicativeParameterName)</div>\n              \
             <small class=\"text-muted pull-right\">Line [1]</small>\n              <p>\n              <small>string</small>\n              </p>\n            \
             </div>\n          </div>\n          \n          <div class=\"list-item\">"
        ), "{out}");
    }

    #[test]
    fn is_the_gems_page_byte_for_byte() {
        // tests/fixtures/greeter.html is the gem's `-f html` of tests/smells.rs's GREETER.
        let mut w = warning(
            "TooManyStatements",
            "Greeter#greet",
            "has approx 6 statements",
            &[4],
        );
        w.source = "lib/greeter.rb".into();
        let expected = include_str!("../../tests/fixtures/greeter.html");
        assert_eq!(
            render(&[Examined::new("lib/greeter.rb", vec![w])]),
            expected
        );
    }

    #[test]
    fn escapes_values() {
        let w = warning(
            "RepeatedConditional",
            "C",
            "tests 'a < b' at least 3 times",
            &[1, 4],
        );
        let out = render(&[Examined::new("string", vec![w])]);
        assert!(out.contains("tests 'a &lt; b' at least 3 times"));
        assert!(out.contains("Line [1, 4]"));
    }
}
