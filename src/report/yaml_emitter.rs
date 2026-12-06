//! A YAML emitter that writes what Ruby's `to_yaml` writes, for the values the
//! YAML report and `--todo` produce: strings, integers, booleans, nil and
//! block sequences and mappings of them.
//!
//! `to_yaml` is two programs. Psych picks a style for each string (plain,
//! quoted, literal) from what the string would read back as; libyaml then
//! overrides that style where YAML does not allow it, and wraps long scalars
//! at 80 columns. Both are ported, so the bytes match.
//!
//! ref: psych/visitors/yaml_tree.rb#visit_String, psych/scalar_scanner.rb#tokenize,
//! libyaml src/emitter.c (0.2.5)

use regex::Regex;
use std::sync::LazyLock;

/// A value to dump.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

/// `node.to_yaml`: a document with an explicit `---`.
pub fn dump(node: &Node) -> String {
    let mut e = Emitter::new();
    // ref: emitter.c#yaml_emitter_emit_document_start
    e.write_indent();
    e.write_indicator("---", true, false, false);
    e.node(node, Ctx::default());
    // ref: emitter.c#yaml_emitter_emit_document_end
    e.write_indent();
    e.out
}

/// libyaml's defaults; Psych sets neither.
const BEST_INDENT: i32 = 2;
const BEST_WIDTH: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Plain,
    Single,
    Double,
    Literal,
    /// `'<<'` tagged `!!str`, so it does not read back as a merge key.
    TaggedSingle,
}

/// ref: emitter.c#yaml_emitter_emit_node's `mapping_context` and
/// `simple_key_context`.
#[derive(Debug, Clone, Copy, Default)]
struct Ctx {
    mapping: bool,
    simple_key: bool,
}

#[derive(Debug)]
struct Emitter {
    out: String,
    column: usize,
    whitespace: bool,
    indention: bool,
    indent: i32,
}

impl Emitter {
    fn new() -> Emitter {
        Emitter {
            out: String::new(),
            column: 0,
            whitespace: true,
            indention: true,
            indent: -1,
        }
    }

    fn node(&mut self, node: &Node, ctx: Ctx) {
        match node {
            // ref: emitter.c#yaml_emitter_check_empty_sequence — empty
            // collections are written in flow style.
            Node::Seq(items) if items.is_empty() => self.empty_flow("[", "]"),
            Node::Map(entries) if entries.is_empty() => self.empty_flow("{", "}"),
            Node::Seq(items) => self.block_sequence(items, ctx),
            Node::Map(entries) => self.block_mapping(entries),
            Node::Str(s) => self.scalar(s, psych_style(s), ctx),
            // ref: yaml_tree.rb#visit_Integer, #visit_TrueClass, #visit_NilClass
            Node::Int(i) => self.scalar(&i.to_string(), Style::Plain, ctx),
            Node::Bool(b) => self.scalar(if *b { "true" } else { "false" }, Style::Plain, ctx),
            Node::Null => self.scalar("", Style::Plain, ctx),
        }
    }

    /// ref: emitter.c#yaml_emitter_emit_flow_sequence_item with no items
    fn empty_flow(&mut self, open: &str, close: &str) {
        self.write_indicator(open, true, true, false);
        self.write_indicator(close, false, false, false);
    }

    /// ref: emitter.c#yaml_emitter_emit_block_sequence_item
    fn block_sequence(&mut self, items: &[Node], ctx: Ctx) {
        let saved = self.indent;
        // A sequence that is a mapping value is not indented ("indentless").
        self.increase_indent(false, ctx.mapping && !self.indention);
        for item in items {
            self.write_indent();
            self.write_indicator("-", true, false, true);
            self.node(item, Ctx::default());
        }
        self.indent = saved;
    }

    /// ref: emitter.c#yaml_emitter_emit_block_mapping_key, #..._value
    fn block_mapping(&mut self, entries: &[(String, Node)]) {
        let saved = self.indent;
        self.increase_indent(false, false);
        for (key, value) in entries {
            self.write_indent();
            let key_ctx = Ctx {
                mapping: true,
                simple_key: true,
            };
            self.scalar(key, psych_style(key), key_ctx);
            self.write_indicator(":", false, false, false);
            let value_ctx = Ctx {
                mapping: true,
                simple_key: false,
            };
            self.node(value, value_ctx);
        }
        self.indent = saved;
    }

    /// ref: emitter.c#yaml_emitter_emit_scalar
    fn scalar(&mut self, value: &str, requested: Style, ctx: Ctx) {
        let style = select_style(value, requested, ctx.simple_key);
        let saved = self.indent;
        self.increase_indent(true, false);
        let allow_breaks = !ctx.simple_key;
        match style {
            Style::Plain => self.write_plain(value, allow_breaks),
            Style::Single => self.write_single_quoted(value, allow_breaks),
            Style::Double => self.write_double_quoted(value, allow_breaks),
            Style::Literal => self.write_literal(value),
            Style::TaggedSingle => {
                // ref: emitter.c#yaml_emitter_write_tag_handle, `!!` + `str`
                self.write_indicator("!!str", true, false, false);
                self.write_single_quoted(value, allow_breaks);
            }
        }
        self.indent = saved;
    }

    /// ref: emitter.c#yaml_emitter_write_plain_scalar
    fn write_plain(&mut self, value: &str, allow_breaks: bool) {
        // No trailing space after `key:` for an empty value.
        if !self.whitespace && !value.is_empty() {
            self.put(' ');
        }
        let chars: Vec<char> = value.chars().collect();
        let mut spaces = false;
        let mut breaks = false;
        for (i, &c) in chars.iter().enumerate() {
            if c == ' ' {
                if allow_breaks
                    && !spaces
                    && self.column > BEST_WIDTH
                    && chars.get(i + 1) != Some(&' ')
                {
                    self.write_indent();
                } else {
                    self.put(c);
                }
                spaces = true;
            } else if is_break(c) {
                if !breaks && c == '\n' {
                    self.put_break();
                }
                self.write_break(c);
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent();
                }
                self.put(c);
                self.indention = false;
                spaces = false;
                breaks = false;
            }
        }
        self.whitespace = false;
        self.indention = false;
    }

    /// ref: emitter.c#yaml_emitter_write_single_quoted_scalar
    fn write_single_quoted(&mut self, value: &str, allow_breaks: bool) {
        self.write_indicator("'", true, false, false);
        let chars: Vec<char> = value.chars().collect();
        let last = chars.len().saturating_sub(1);
        let mut spaces = false;
        let mut breaks = false;
        for (i, &c) in chars.iter().enumerate() {
            if c == ' ' {
                if allow_breaks
                    && !spaces
                    && self.column > BEST_WIDTH
                    && i != 0
                    && i != last
                    && chars.get(i + 1) != Some(&' ')
                {
                    self.write_indent();
                } else {
                    self.put(c);
                }
                spaces = true;
            } else if is_break(c) {
                if !breaks && c == '\n' {
                    self.put_break();
                }
                self.write_break(c);
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent();
                }
                if c == '\'' {
                    self.put('\'');
                }
                self.put(c);
                self.indention = false;
                spaces = false;
                breaks = false;
            }
        }
        if breaks {
            self.write_indent();
        }
        self.write_indicator("'", false, false, false);
        self.whitespace = false;
        self.indention = false;
    }

    /// ref: emitter.c#yaml_emitter_write_double_quoted_scalar
    fn write_double_quoted(&mut self, value: &str, allow_breaks: bool) {
        self.write_indicator("\"", true, false, false);
        let chars: Vec<char> = value.chars().collect();
        let last = chars.len().saturating_sub(1);
        let mut spaces = false;
        for (i, &c) in chars.iter().enumerate() {
            if !is_printable(c) || c == '\u{FEFF}' || is_break(c) || c == '"' || c == '\\' {
                self.put('\\');
                match escape(c) {
                    Some(short) => self.put(short),
                    None => {
                        let code = u32::from(c);
                        let hex = if code <= 0xFF {
                            format!("x{code:02X}")
                        } else if code <= 0xFFFF {
                            format!("u{code:04X}")
                        } else {
                            format!("U{code:08X}")
                        };
                        for h in hex.chars() {
                            self.put(h);
                        }
                    }
                }
                spaces = false;
            } else if c == ' ' {
                if allow_breaks && !spaces && self.column > BEST_WIDTH && i != 0 && i != last {
                    self.write_indent();
                    if chars.get(i + 1) == Some(&' ') {
                        self.put('\\');
                    }
                } else {
                    self.put(c);
                }
                spaces = true;
            } else {
                self.put(c);
                spaces = false;
            }
        }
        self.write_indicator("\"", false, false, false);
        self.whitespace = false;
        self.indention = false;
    }

    /// ref: emitter.c#yaml_emitter_write_literal_scalar
    fn write_literal(&mut self, value: &str) {
        self.write_indicator("|", true, false, false);
        self.write_block_scalar_hints(value);
        self.put_break();
        self.indention = true;
        self.whitespace = true;
        let mut breaks = true;
        for c in value.chars() {
            if is_break(c) {
                self.write_break(c);
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent();
                }
                self.put(c);
                self.indention = false;
                breaks = false;
            }
        }
    }

    /// ref: emitter.c#yaml_emitter_write_block_scalar_hints
    fn write_block_scalar_hints(&mut self, value: &str) {
        if value
            .chars()
            .next()
            .is_some_and(|c| c == ' ' || is_break(c))
        {
            self.write_indicator(&BEST_INDENT.to_string(), false, false, false);
        }
        let mut rev = value.chars().rev();
        let chomp = match rev.next() {
            None => Some("-"),
            Some(c) if !is_break(c) => Some("-"),
            Some(_) => match rev.next() {
                None => Some("+"),
                Some(c) if is_break(c) => Some("+"),
                Some(_) => None,
            },
        };
        if let Some(hint) = chomp {
            self.write_indicator(hint, false, false, false);
        }
    }

    /// ref: emitter.c#yaml_emitter_write_indicator
    fn write_indicator(
        &mut self,
        indicator: &str,
        need_whitespace: bool,
        is_whitespace: bool,
        is_indention: bool,
    ) {
        if need_whitespace && !self.whitespace {
            self.put(' ');
        }
        for c in indicator.chars() {
            self.put(c);
        }
        self.whitespace = is_whitespace;
        self.indention = self.indention && is_indention;
    }

    /// ref: emitter.c#yaml_emitter_write_indent
    fn write_indent(&mut self) {
        let indent = usize::try_from(self.indent).unwrap_or(0);
        if !self.indention || self.column > indent || (self.column == indent && !self.whitespace) {
            self.put_break();
        }
        while self.column < indent {
            self.put(' ');
        }
        self.whitespace = true;
        self.indention = true;
    }

    /// ref: emitter.c#yaml_emitter_increase_indent
    fn increase_indent(&mut self, flow: bool, indentless: bool) {
        if self.indent < 0 {
            self.indent = if flow { BEST_INDENT } else { 0 };
        } else if !indentless {
            self.indent += BEST_INDENT;
        }
    }

    fn put(&mut self, c: char) {
        self.out.push(c);
        self.column += 1;
    }

    fn put_break(&mut self) {
        self.out.push('\n');
        self.column = 0;
    }

    /// ref: emitter.c#WRITE_BREAK
    fn write_break(&mut self, c: char) {
        if c == '\n' {
            self.put_break();
        } else {
            self.out.push(c);
            self.column = 0;
        }
    }
}

/// The double-quoted escapes with a one-letter form.
fn escape(c: char) -> Option<char> {
    Some(match c {
        '\0' => '0',
        '\x07' => 'a',
        '\x08' => 'b',
        '\t' => 't',
        '\n' => 'n',
        '\x0B' => 'v',
        '\x0C' => 'f',
        '\r' => 'r',
        '\x1B' => 'e',
        '"' => '"',
        '\\' => '\\',
        '\u{85}' => 'N',
        '\u{A0}' => '_',
        '\u{2028}' => 'L',
        '\u{2029}' => 'P',
        _ => return None,
    })
}

/// ref: yaml_private.h#IS_PRINTABLE. Characters outside the BMP are not
/// printable to libyaml, so an emoji forces double quotes.
fn is_printable(c: char) -> bool {
    matches!(u32::from(c), 0x0A | 0x20..=0x7E | 0xA0..=0xD7FF | 0xE000..=0xFFFD) && c != '\u{FEFF}'
}

/// ref: yaml_private.h#IS_BREAK
fn is_break(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// ref: yaml_private.h#IS_BLANKZ; `None` is the end of the string.
fn is_blankz(c: Option<char>) -> bool {
    match c {
        None | Some(' ' | '\t' | '\0') => true,
        Some(c) => is_break(c),
    }
}

/// What libyaml allows for a scalar. ref: emitter.c#yaml_emitter_analyze_scalar
#[derive(Debug, Clone, Copy)]
struct Analysis {
    block_plain_allowed: bool,
    single_quoted_allowed: bool,
    block_allowed: bool,
}

fn analyze(value: &str) -> Analysis {
    let chars: Vec<char> = value.chars().collect();
    if chars.is_empty() {
        return Analysis {
            block_plain_allowed: true,
            single_quoted_allowed: true,
            block_allowed: false,
        };
    }
    let mut block_indicators = value.starts_with("---") || value.starts_with("...");
    let mut line_breaks = false;
    let mut special_characters = false;
    let mut leading = false;
    let mut trailing_space = false;
    let mut trailing_break = false;
    let mut break_space = false;
    let mut space_break = false;
    let mut previous_space = false;
    let mut previous_break = false;
    let mut preceded_by_whitespace = true;
    let last = chars.len() - 1;
    for (i, &c) in chars.iter().enumerate() {
        let followed_by_whitespace = is_blankz(chars.get(i + 1).copied());
        if i == 0 {
            if matches!(
                c,
                '#' | ','
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '&'
                    | '*'
                    | '!'
                    | '|'
                    | '>'
                    | '\''
                    | '"'
                    | '%'
                    | '@'
                    | '`'
            ) || (matches!(c, '?' | ':' | '-') && followed_by_whitespace)
            {
                block_indicators = true;
            }
        } else if (c == ':' && followed_by_whitespace) || (c == '#' && preceded_by_whitespace) {
            block_indicators = true;
        }
        if !is_printable(c) {
            special_characters = true;
        }
        if is_break(c) {
            line_breaks = true;
        }
        if c == ' ' {
            leading |= i == 0;
            trailing_space |= i == last;
            break_space |= previous_break;
            previous_space = true;
            previous_break = false;
        } else if is_break(c) {
            leading |= i == 0;
            trailing_break |= i == last;
            space_break |= previous_space;
            previous_space = false;
            previous_break = true;
        } else {
            previous_space = false;
            previous_break = false;
        }
        preceded_by_whitespace = is_blankz(Some(c));
    }
    let mut a = Analysis {
        block_plain_allowed: true,
        single_quoted_allowed: true,
        block_allowed: true,
    };
    if leading || trailing_space || trailing_break || line_breaks || block_indicators {
        a.block_plain_allowed = false;
    }
    if trailing_space {
        a.block_allowed = false;
    }
    if break_space {
        a.block_plain_allowed = false;
        a.single_quoted_allowed = false;
    }
    if space_break || special_characters {
        a.block_plain_allowed = false;
        a.single_quoted_allowed = false;
        a.block_allowed = false;
    }
    a
}

/// ref: emitter.c#yaml_emitter_select_scalar_style, outside flow context.
fn select_style(value: &str, requested: Style, simple_key: bool) -> Style {
    let a = analyze(value);
    let mut style = requested;
    if style == Style::Plain && (!a.block_plain_allowed || (value.is_empty() && simple_key)) {
        style = Style::Single;
    }
    if style == Style::Single && !a.single_quoted_allowed {
        style = Style::Double;
    }
    if style == Style::Literal && (!a.block_allowed || simple_key) {
        style = Style::Double;
    }
    style
}

/// The style Psych asks for. ref: yaml_tree.rb#visit_String
fn psych_style(s: &str) -> Style {
    static NON_WORD_START: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?m)^[^\w][^"]*$"#).ok());
    static OCTAL_LIKE: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\A0[0-7]*[89]").ok());
    if has_inner_newline(s) {
        Style::Literal
    } else if s == "<<" {
        Style::TaggedSingle
    } else if matches!(s, "y" | "Y" | "n" | "N") || matches_re(&NON_WORD_START, s) {
        Style::Double
    } else if !tokenizes_as_string(s) || matches_re(&OCTAL_LIKE, s) {
        Style::Single
    } else {
        Style::Plain
    }
}

/// `s.match?(/\n(?!\Z)/)`: a newline that is not the string's last
/// character, nor the one before a final newline.
fn has_inner_newline(s: &str) -> bool {
    let len = s.len();
    s.match_indices('\n').any(|(i, _)| {
        let after = i + 1;
        !(after == len || (after == len - 1 && s.ends_with('\n')))
    })
}

fn matches_re(re: &LazyLock<Option<Regex>>, s: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(s))
}

/// Whether Psych would read `s` back as a String, so it can stay unquoted.
///
/// ref: scalar_scanner.rb#tokenize. Ruby's `^` and `$` match at line
/// boundaries, hence `(?m)`; its `\d` and `\s` are ASCII, hence the explicit
/// classes.
fn tokenizes_as_string(s: &str) -> bool {
    macro_rules! re {
        ($name:ident, $pattern:expr) => {
            static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($pattern).ok());
        };
    }
    re!(
        STRINGISH,
        r"(?m)^[^0-9.:\-]?[\p{Alphabetic}_ \t\n\x0B\x0C\r!@\#\$%\^\&\*\(\)\{\}<>\|/\\\~;=]+"
    );
    re!(NOT_YTONF, r"(?mi)^[^ytonf\~]");
    re!(NULL, r"(?mi)^null$");
    re!(TRUE, r"(?mi)^(yes|true|on)$");
    re!(FALSE, r"(?mi)^(no|false|off)$");
    re!(
        TIME,
        r"(?m)^-?[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(?:[Tt]|[ \t\n\x0B\x0C\r]+)[0-9]{1,2}:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t\n\x0B\x0C\r]*(?:Z|[-+][0-9]{1,2}:?(?:[0-9][0-9])?))?$"
    );
    re!(
        DATE,
        r"(?m)^[0-9]{4}-(?:1[012]|0[0-9]|[0-9])-(?:[12][0-9]|3[01]|0[0-9]|[0-9])$"
    );
    re!(INF, r"(?mi)^(?:\+?\.inf|-\.inf|\.nan)$");
    re!(SYMBOL, r"(?m)^:.");
    re!(
        BASE60,
        r"(?m)^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}(?:\.[0-9_]*)?$"
    );
    re!(
        FLOAT,
        r"(?m)^[-+]?([0-9][0-9_,]*)?\.[0-9]*([eE][-+][0-9]+)?$"
    );
    re!(DOT_ONLY, r"\A[-+]?\.\n?\z");
    re!(
        INTEGER,
        r"(?m)^(?:[-+]?0b[_,]*[0-1][0-1_,]*|[-+]?0[_,]*[0-7][0-7_,]*|[-+]?(?:0|[1-9](?:[0-9]|,[0-9]|_[0-9])*)|[-+]?0x[_,]*[0-9a-fA-F][0-9a-fA-F_,]*)$"
    );

    if s.is_empty() {
        return false;
    }
    if matches_re(&STRINGISH, s) || s.contains('\n') {
        if s.chars().count() > 5 || matches_re(&NOT_YTONF, s) {
            return true;
        }
        return !(s == "~"
            || matches_re(&NULL, s)
            || matches_re(&TRUE, s)
            || matches_re(&FALSE, s));
    }
    if [&TIME, &DATE, &INF, &SYMBOL, &BASE60]
        .iter()
        .any(|re| matches_re(re, s))
    {
        return false;
    }
    if matches_re(&FLOAT, s) {
        return matches_re(&DOT_ONLY, s);
    }
    !matches_re(&INTEGER, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Node {
        Node::Str(v.to_string())
    }

    #[test]
    fn empty_collections_are_flow_style() {
        // ref: spec/reek/report/yaml_report_spec.rb:21
        assert_eq!(dump(&Node::Seq(vec![])), "--- []\n");
        assert_eq!(dump(&Node::Map(vec![])), "--- {}\n");
        assert_eq!(
            dump(&Node::Map(vec![("a".into(), Node::Seq(vec![]))])),
            "---\na: []\n"
        );
    }

    #[test]
    fn nests_like_psych() {
        let node = Node::Seq(vec![
            Node::Seq(vec![Node::Int(1), Node::Seq(vec![Node::Int(2)])]),
            Node::Map(vec![(
                "a".into(),
                Node::Map(vec![("b".into(), Node::Int(1))]),
            )]),
        ]);
        assert_eq!(dump(&node), "---\n- - 1\n  - - 2\n- a:\n    b: 1\n");
    }

    #[test]
    fn scalars_of_other_types() {
        let node = Node::Map(vec![
            ("t".into(), Node::Bool(true)),
            ("n".into(), Node::Null),
            ("i".into(), Node::Int(-3)),
        ]);
        assert_eq!(dump(&node), "---\nt: true\n\"n\":\ni: -3\n");
    }

    /// `tests/fixtures/psych_yaml.jsonl` holds, for each string, Ruby 4.0's
    /// `to_yaml` (Psych 5.3.1 on libyaml 0.2.5) of the two shapes this crate
    /// dumps: a report entry and a `--todo` file.
    #[test]
    fn matches_psych_on_the_corpus() {
        let corpus = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/psych_yaml.jsonl"
        ))
        .unwrap();
        let mut failures = Vec::new();
        for line in corpus.lines() {
            let case: serde_json::Value = serde_json::from_str(line).unwrap();
            let input = case["in"].as_str().unwrap();
            let report = Node::Seq(vec![Node::Map(vec![
                ("context".into(), s("C")),
                ("message".into(), s(input)),
                ("lines".into(), Node::Seq(vec![Node::Int(1)])),
            ])]);
            let todo = Node::Map(vec![(
                "detectors".into(),
                Node::Map(vec![(
                    "X".into(),
                    Node::Map(vec![("exclude".into(), Node::Seq(vec![s(input)]))]),
                )]),
            )]);
            for (shape, node) in [("report", report), ("todo", todo)] {
                let expected = case[shape].as_str().unwrap();
                let actual = dump(&node);
                if actual != expected {
                    failures.push(format!(
                        "{input:?} as {shape}:\nexpected {expected:?}\n  actual {actual:?}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
