//! The reports: text, YAML, JSON, XML (checkstyle), GitHub workflow commands
//! and HTML.
//!
//! ref: lib/reek/report.rb, lib/reek/report/*.rb
//!
//! Each report renders to a `String`; the CLI prints it. A report gets the
//! examined sources in the order the source locator found them.

mod color;
pub mod github;
pub mod html;
pub mod json;
pub mod text;
pub mod xml;
pub mod yaml;
pub mod yaml_emitter;

use crate::smell_warning::SmellWarning;

/// One examined source: its origin and its smells, sorted and de-duplicated.
///
/// ref: lib/reek/examiner.rb (`origin`, `smells`, `smells_count`, `smelly?`)
#[derive(Debug, Clone)]
pub struct Examined {
    pub origin: String,
    pub smells: Vec<SmellWarning>,
}

impl Examined {
    pub fn new(origin: impl Into<String>, smells: Vec<SmellWarning>) -> Examined {
        Examined {
            origin: origin.into(),
            smells,
        }
    }

    /// ref: examiner.rb#smells_count
    pub fn smells_count(&self) -> usize {
        self.smells.len()
    }

    /// ref: examiner.rb#smelly?
    pub fn smelly(&self) -> bool {
        !self.smells.is_empty()
    }
}

/// Every smell of every source, in source order. ref: base_report.rb#smells
pub fn smells(examined: &[Examined]) -> impl Iterator<Item = &SmellWarning> {
    examined.iter().flat_map(|e| e.smells.iter())
}

/// The report formats, in the order `--help` lists them.
///
/// ref: report.rb#REPORT_CLASSES
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Html,
    Text,
    Yaml,
    Json,
    Xml,
    Github,
}

impl Format {
    /// Each format with the name `--format` takes.
    pub const ALL: [(&'static str, Format); 6] = [
        ("html", Format::Html),
        ("text", Format::Text),
        ("yaml", Format::Yaml),
        ("json", Format::Json),
        ("xml", Format::Xml),
        ("github", Format::Github),
    ];
}

/// The whole report in one go. `text` only reads `options`.
///
/// The CLI prints the text report's progress as each source is examined, so
/// it calls `text`'s parts itself rather than this.
pub fn render(format: Format, examined: &[Examined], options: &text::TextOptions) -> String {
    match format {
        Format::Html => html::render(examined),
        Format::Yaml => yaml::render(examined),
        Format::Json => json::render(examined),
        Format::Xml => xml::render(examined),
        Format::Github => github::render(examined),
        Format::Text => text::render(examined, options),
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::smell_warning::SmellWarning;
    use serde_json::json;

    /// ref: spec/factories/factories.rb — the `smell_warning` factory.
    pub(crate) fn warning(
        smell_type: &str,
        context: &str,
        message: &str,
        lines: &[u32],
    ) -> SmellWarning {
        SmellWarning {
            smell_type: smell_type.into(),
            source: "string".into(),
            context: context.into(),
            lines: lines.to_vec(),
            message: message.into(),
            parameters: vec![],
        }
    }

    /// The two smells the gem's report specs get from
    /// `def simple(a) a[3] end`.
    pub(crate) fn simple_smells() -> Vec<SmellWarning> {
        let mut param = warning(
            "UncommunicativeParameterName",
            "simple",
            "has the parameter name 'a'",
            &[1],
        );
        param.parameters = vec![("name".into(), json!("a"))];
        let utility = warning(
            "UtilityFunction",
            "simple",
            "doesn't depend on instance state (maybe move it to another class?)",
            &[1],
        );
        vec![param, utility]
    }
}
