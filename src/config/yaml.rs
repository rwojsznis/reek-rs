//! A YAML reader that gives Psych's answers for the YAML reek reads.
//!
//! ref: psych/scalar_scanner.rb#tokenize, psych/visitors/to_ruby.rb#deserialize
//! (Psych 5, as bundled with Ruby 4.0)

use super::value::{Map, Pattern, Value};
use regex::Regex;
use saphyr_parser::{Event, Parser, ScalarStyle, Tag};
use std::sync::LazyLock;

/// The Ruby classes, beyond the basic ones, that a `safe_load` call permits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Permitted {
    /// A plain `:name` scalar is a Symbol, which reads as the String `name`.
    pub(crate) symbol: bool,
    /// `!ruby/regexp /source/flags` is a Regexp.
    pub(crate) regexp: bool,
}

/// `.reek.yml`: `YAML.load_file` permits Symbol.
/// ref: configuration_file_finder.rb#load_from_file
pub(crate) const FILE: Permitted = Permitted {
    symbol: true,
    regexp: false,
};

/// Source comments: `YAML.safe_load(options, permitted_classes: [Regexp])`.
/// ref: code_comment.rb#parsed_options
pub(crate) const COMMENT: Permitted = Permitted {
    symbol: false,
    regexp: true,
};

/// What kind of failure stopped a document being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    /// `Psych::SyntaxError`.
    Syntax,
    /// `Psych::DisallowedClass`.
    DisallowedClass,
    /// `Psych::AliasesNotEnabled`.
    Alias,
    /// A value Psych cannot build: an `ArgumentError`, a `RegexpError`.
    Invalid,
}

/// Why a document could not be read, with a message in Psych's style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct YamlError {
    pub(crate) kind: ErrorKind,
    pub(crate) message: String,
}

/// Reads the first document of `src`. An empty document is `Null`. Later
/// documents are not read, as `Psych.load` stops after the first.
///
/// Mapping keys become Strings (`1:` is the key `"1"`); the values reek
/// reads are keyed by String anyway, and a non-String key is an unknown key.
///
/// # Errors
///
/// See [`ErrorKind`].
pub(crate) fn load(src: &str, permitted: Permitted) -> Result<Value, YamlError> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut events = Vec::new();
    for item in Parser::new_from_str(src) {
        let (event, span) = item.map_err(|e| YamlError {
            kind: ErrorKind::Syntax,
            message: format!(
                "{} at line {} column {}",
                e.info(),
                e.marker().line(),
                e.marker().col() + 1
            ),
        })?;
        match event {
            Event::DocumentEnd | Event::StreamEnd => break,
            Event::Nothing | Event::StreamStart | Event::DocumentStart(_) => {}
            Event::Alias(_) => {
                return Err(YamlError {
                    kind: ErrorKind::Alias,
                    message: format!(
                        "YAML aliases are not supported (line {})",
                        span.start.line()
                    ),
                });
            }
            event => events.push(event),
        }
    }
    let mut pos = 0;
    build(&events, &mut pos, permitted)
}

/// The node starting at `events[*pos]`, which is left just past it.
///
/// ref: psych/visitors/to_ruby.rb#visit_Psych_Nodes_Sequence, #revive_hash
fn build(events: &[Event<'_>], pos: &mut usize, permitted: Permitted) -> Result<Value, YamlError> {
    let Some(event) = events.get(*pos) else {
        return Ok(Value::Null);
    };
    *pos += 1;
    match event {
        Event::Scalar(text, style, _, tag) => deserialize(text, *style, tag.as_deref(), permitted),
        Event::SequenceStart(..) => {
            let mut items = Vec::new();
            while !matches!(events.get(*pos), Some(Event::SequenceEnd) | None) {
                items.push(build(events, pos, permitted)?);
            }
            *pos += 1;
            Ok(Value::Array(items))
        }
        Event::MappingStart(..) => {
            let mut map = Map::new();
            while !matches!(events.get(*pos), Some(Event::MappingEnd) | None) {
                let key = build(events, pos, permitted)?;
                let value = build(events, pos, permitted)?;
                map.insert(key_string(&key), value);
            }
            *pos += 1;
            Ok(Value::Map(map))
        }
        _ => Ok(Value::Null),
    }
}

/// A key as Ruby's `to_s` writes it.
fn key_string(key: &Value) -> String {
    match key {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Str(s) => s.clone(),
        Value::Regex(p) => format!("(?-mix:{})", p.source()),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(key_string).collect::<Vec<_>>().join(", ")
        ),
        Value::Map(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{k} => {}", key_string(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// One scalar. A quoted scalar is a String, an untagged plain one is
/// tokenized, and a few tags are honoured.
///
/// ref: psych/visitors/to_ruby.rb#deserialize
fn deserialize(
    text: &str,
    style: ScalarStyle,
    tag: Option<&Tag>,
    permitted: Permitted,
) -> Result<Value, YamlError> {
    let Some(tag) = tag else {
        return if style == ScalarStyle::Plain {
            tokenize(text, permitted)
        } else {
            Ok(Value::Str(text.to_string()))
        };
    };
    let tag = format!("{}{}", tag.handle, tag.suffix);
    match tag.as_str() {
        "!ruby/regexp" => regexp(text, permitted),
        "tag:yaml.org,2002:str" | "!str" => Ok(Value::Str(text.to_string())),
        "tag:yaml.org,2002:binary" | "!binary" => Ok(Value::Str(
            String::from_utf8_lossy(&unpack_base64(text)).into_owned(),
        )),
        "tag:yaml.org,2002:float" | "!float" => match tokenize(text, permitted)? {
            Value::Float(f) => Ok(Value::Float(f)),
            #[allow(
                clippy::cast_precision_loss,
                reason = "Ruby's Float() loses the same digits"
            )]
            Value::Int(i) => Ok(Value::Float(i as f64)),
            _ => Err(invalid(format!("invalid value for Float(): {text:?}"))),
        },
        t if t.starts_with("!ruby/string") || t.starts_with("!str:") => {
            Ok(Value::Str(text.to_string()))
        }
        t if t.starts_with("!ruby/sym") => symbol(text, permitted),
        _ => tokenize(text, permitted),
    }
}

/// `!ruby/regexp /source/flags`. Ruby's `i`, `m` and `x` become the inline
/// flags `i`, `s` and `x`; `n` (no encoding) has no counterpart.
///
/// ref: psych/visitors/to_ruby.rb#deserialize, `when "!ruby/regexp"`
fn regexp(text: &str, permitted: Permitted) -> Result<Value, YamlError> {
    if !permitted.regexp {
        return Err(disallowed("Regexp"));
    }
    // `/^\/(?<string>.*)\/(?<options>[mixn]*)$/m`: the greedy `.*` ends at
    // the last slash.
    let parts = text
        .strip_prefix('/')
        .and_then(|rest| rest.rfind('/').map(|i| (&rest[..i], &rest[i + 1..])))
        .filter(|(_, options)| options.chars().all(|c| "mixn".contains(c)));
    let Some((source, options)) = parts else {
        return Err(invalid(format!("{text:?} is not a Regexp")));
    };
    let source = source.replace("\\/", "/");
    let mut flags = String::new();
    for (ruby, rust) in [('i', 'i'), ('m', 's'), ('x', 'x')] {
        if options.contains(ruby) {
            flags.push(rust);
        }
    }
    let source = if flags.is_empty() {
        source
    } else {
        format!("(?{flags}){source}")
    };
    Pattern::new(&source).map(Value::Regex).map_err(invalid)
}

/// Ruby's `unpack('m')`: base64 that skips what is not in the alphabet and
/// stops at the padding.
fn unpack_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut bits: u32 = 0;
    let mut count = 0;
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.extend(u8::try_from((bits >> count) & 0xff));
        }
    }
    out
}

fn symbol(name: &str, permitted: Permitted) -> Result<Value, YamlError> {
    if permitted.symbol {
        Ok(Value::Str(name.to_string()))
    } else {
        Err(disallowed("Symbol"))
    }
}

fn disallowed(class: &str) -> YamlError {
    YamlError {
        kind: ErrorKind::DisallowedClass,
        message: format!("Tried to load unspecified class: {class}"),
    }
}

fn invalid(message: String) -> YamlError {
    YamlError {
        kind: ErrorKind::Invalid,
        message,
    }
}

/// A static pattern. One that fails to compile matches nothing, which the
/// tests would show; shipped code must not panic.
fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

fn is_match(re: &LazyLock<Option<Regex>>, text: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(text))
}

static TIME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"^-?[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(?:[Tt]|[ \t\n\x0B\x0C\r]+)[0-9]{1,2}:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t\n\x0B\x0C\r]*(?:Z|[-+][0-9]{1,2}:?(?:[0-9][0-9])?))?$",
    )
});
static DATE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^([0-9]{4})-(1[012]|0[0-9]|[0-9])-([12][0-9]|3[01]|0[0-9]|[0-9])$"));
static SEXAGESIMAL_INT: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}$"));
static SEXAGESIMAL_FLOAT: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}\.[0-9_]*$"));
static FLOAT: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"^[-+]?([0-9][0-9_,]*)?\.[0-9]*([eE][-+][0-9]+)?$"));
static INTEGER_LEGACY: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"^(?:[-+]?0b[_,]*[0-1][0-1_,]*|[-+]?0[_,]*[0-7][0-7_,]*|[-+]?(?:0|[1-9](?:[0-9]|,[0-9]|_[0-9])*)|[-+]?0x[_,]*[0-9a-fA-F][0-9a-fA-F_,]*)$",
    )
});

/// Ruby's `\s`.
pub(crate) fn is_ruby_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// What Psych makes of a plain scalar.
///
/// ref: psych/scalar_scanner.rb#tokenize (with `strict_integer: false`)
fn tokenize(text: &str, permitted: Permitted) -> Result<Value, YamlError> {
    if text.is_empty() {
        return Ok(Value::Null);
    }
    if looks_like_a_string(text) {
        return Ok(null_or_bool(text).unwrap_or_else(|| Value::Str(text.to_string())));
    }
    if is_match(&TIME, text) {
        return Err(disallowed("Time"));
    }
    // Psych asks its class loader for Date before parsing, so even
    // `2001-02-30` is refused.
    if is_match(&DATE, text) {
        return Err(disallowed("Date"));
    }
    let lower = text.to_ascii_lowercase();
    if lower == ".inf" || lower == "+.inf" {
        return Ok(Value::Float(f64::INFINITY));
    }
    if lower == "-.inf" {
        return Ok(Value::Float(f64::NEG_INFINITY));
    }
    if lower == ".nan" {
        return Ok(Value::Float(f64::NAN));
    }
    if let Some(name) = text.strip_prefix(':').filter(|n| !n.is_empty()) {
        // `/^:(["'])(.*)\1/`: a quoted symbol name.
        let quoted = ['"', '\''].iter().find_map(|&q| {
            name.strip_prefix(q)
                .and_then(|rest| rest.rfind(q).map(|i| &rest[..i]))
        });
        let name = quoted.map_or(name, |n| n.strip_prefix(':').unwrap_or(n));
        return symbol(name, permitted);
    }
    if is_match(&SEXAGESIMAL_INT, text) {
        let total = text
            .split(':')
            .enumerate()
            .map(|(e, n)| i128::from(ruby_to_i(n)) * 60i128.pow(place(e)))
            .sum();
        return Ok(int_value(total));
    }
    if is_match(&SEXAGESIMAL_FLOAT, text) {
        let total = text
            .split(':')
            .enumerate()
            .map(|(e, n)| ruby_to_f(n) * 60f64.powi(i32::try_from(place(e)).unwrap_or(0)))
            .sum();
        return Ok(Value::Float(total));
    }
    if is_match(&FLOAT, text) {
        if matches!(text, "." | "-." | "+.") {
            return Ok(Value::Str(text.to_string()));
        }
        let digits: String = text.chars().filter(|c| !matches!(c, ',' | '_')).collect();
        // `gsub(/\.([Ee]|$)/, '\1')`
        let digits = digits.strip_suffix('.').map_or_else(
            || digits.replacen(".e", "e", 1).replacen(".E", "E", 1),
            str::to_string,
        );
        return digits
            .parse::<f64>()
            .map(Value::Float)
            .map_err(|_| invalid(format!("invalid value for Float(): {text:?}")));
    }
    if is_match(&INTEGER_LEGACY, text) {
        return Ok(parse_int(text).map_or_else(|| Value::Str(text.to_string()), int_value));
    }
    Ok(Value::Str(text.to_string()))
}

/// `/^[^\d.:-]?[[:alpha:]_\s!@#$%\^&*(){}<>|\/\\~;=]+/`, or a newline.
fn looks_like_a_string(text: &str) -> bool {
    let word =
        |c: char| c.is_alphabetic() || is_ruby_space(c) || "_!@#$%^&*(){}<>|/\\~;=".contains(c);
    let mut chars = text.chars();
    let first = chars.next();
    let second = chars.next();
    text.contains('\n')
        || first.is_some_and(word)
        || (first.is_some_and(|c| !c.is_ascii_digit() && !".:-".contains(c))
            && second.is_some_and(word))
}

/// The short words Psych reads as `nil`, `true` or `false`.
fn null_or_bool(text: &str) -> Option<Value> {
    if text.chars().count() > 5 {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "~" | "null" => Some(Value::Null),
        "yes" | "true" | "on" => Some(Value::Bool(true)),
        "no" | "false" | "off" => Some(Value::Bool(false)),
        _ => None,
    }
}

/// The power of 60 for the `e`th part of a sexagesimal number:
/// `60 ** (e - 2).abs`, as Psych computes it (so `12:30` is 45000).
fn place(e: usize) -> u32 {
    u32::try_from(e.abs_diff(2)).unwrap_or(0)
}

/// Ruby's `String#to_i`: a sign, then digits with single underscores.
fn ruby_to_i(text: &str) -> i64 {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut n: i64 = 0;
    let mut previous_underscore = false;
    for c in rest.chars() {
        match c.to_digit(10) {
            Some(digit) => {
                n = n.saturating_mul(10).saturating_add(i64::from(digit));
                previous_underscore = false;
            }
            None if c == '_' && !previous_underscore => previous_underscore = true,
            None => break,
        }
    }
    if negative { -n } else { n }
}

/// Ruby's `String#to_f` on the parts a sexagesimal float can have.
fn ruby_to_f(text: &str) -> f64 {
    text.replace('_', "").parse().unwrap_or(0.0)
}

/// `Integer(string.delete(',_'))`: Ruby's prefixes pick the base.
fn parse_int(text: &str) -> Option<i128> {
    let digits: String = text.chars().filter(|c| !matches!(c, ',' | '_')).collect();
    let (negative, body) = match digits.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, digits.strip_prefix('+').unwrap_or(&digits)),
    };
    let (radix, body) = if let Some(rest) = body.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = body.strip_prefix("0b") {
        (2, rest)
    } else if body.len() > 1 && body.starts_with('0') {
        (8, &body[1..])
    } else {
        (10, body)
    };
    let magnitude = i128::from_str_radix(body, radix).ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// An Integer: exact within 64 bits, a Float beyond, where Ruby would keep
/// every digit.
#[allow(
    clippy::cast_precision_loss,
    reason = "beyond 64 bits only a Float is left"
)]
fn int_value(n: i128) -> Value {
    i64::try_from(n).map_or(Value::Float(n as f64), Value::Int)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(src: &str, permitted: Permitted) -> Result<Value, ErrorKind> {
        super::load(src, permitted).map_err(|e| e.kind)
    }

    fn plain(text: &str) -> Value {
        let doc = format!("{{ k: {text} }}");
        match load(&doc, COMMENT) {
            Ok(Value::Map(m)) => m.get("k").cloned().unwrap(),
            other => panic!("{doc}: {other:?}"),
        }
    }

    fn map(pairs: &[(&str, Value)]) -> Value {
        Value::Map(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone()))
                .collect::<Map>(),
        )
    }

    fn s(text: &str) -> Value {
        Value::Str(text.to_string())
    }

    #[test]
    fn resolves_plain_scalars_as_psych_does() {
        assert_eq!(plain("3"), Value::Int(3));
        assert_eq!(plain("-1"), Value::Int(-1));
        assert_eq!(plain("+12"), Value::Int(12));
        assert_eq!(plain("0x10"), Value::Int(16));
        assert_eq!(plain("010"), Value::Int(8));
        assert_eq!(plain("0b101"), Value::Int(5));
        assert_eq!(plain("1_000"), Value::Int(1000));
        assert_eq!(plain("12:30"), Value::Int(45000));
        assert_eq!(plain("1.5"), Value::Float(1.5));
        assert_eq!(plain(".5"), Value::Float(0.5));
        assert_eq!(plain("5."), Value::Float(5.0));
        assert_eq!(plain("1.0e+3"), Value::Float(1000.0));
        assert_eq!(plain(".inf"), Value::Float(f64::INFINITY));
        assert_eq!(plain("-.inf"), Value::Float(f64::NEG_INFINITY));
        assert_eq!(plain("~"), Value::Null);
        assert_eq!(plain("NULL"), Value::Null);
        assert_eq!(plain("nULL"), Value::Null);
        assert_eq!(plain(""), Value::Null);
        assert_eq!(plain("yes"), Value::Bool(true));
        assert_eq!(plain("ON"), Value::Bool(true));
        assert_eq!(plain("tRUE"), Value::Bool(true));
        assert_eq!(plain("off"), Value::Bool(false));
        assert_eq!(plain("False"), Value::Bool(false));
        // Strings Psych leaves alone.
        assert_eq!(plain("Y"), s("Y"));
        assert_eq!(plain("nil"), s("nil"));
        assert_eq!(plain("1e3"), s("1e3"));
        assert_eq!(plain("0o17"), s("0o17"));
        assert_eq!(plain("08"), s("08"));
        assert_eq!(plain("b c"), s("b c"));
        assert_eq!(plain("b:c"), s("b:c"));
        assert_eq!(plain("/hotel/"), s("/hotel/"));
        assert_eq!(plain("_1"), s("_1"));
        assert_eq!(plain("truely"), s("truely"));
    }

    #[test]
    fn a_quoted_scalar_is_a_string() {
        assert_eq!(plain("'3'"), s("3"));
        assert_eq!(plain("\"true\""), s("true"));
        assert_eq!(plain("'it''s'"), s("it's"));
    }

    #[test]
    fn honours_the_tags_psych_knows() {
        assert_eq!(plain("!!str 3"), s("3"));
        assert_eq!(plain("!!int \"3\""), Value::Int(3));
        assert_eq!(plain("!!float 3"), Value::Float(3.0));
        assert_eq!(plain("!foo 3"), Value::Int(3));
        assert_eq!(plain("!!binary aGVsbG8="), s("hello"));
        assert_eq!(plain("!binary aGVs bG8"), s("hello"));
    }

    #[test]
    fn reads_ruby_regexps_where_permitted() {
        assert_eq!(
            plain("!ruby/regexp /process_/"),
            Value::Regex(Pattern::new("process_").unwrap())
        );
        assert_eq!(
            plain("!ruby/regexp \"/a\\\\/b/\""),
            Value::Regex(Pattern::new("a/b").unwrap())
        );
        // Ruby's flags become inline flags; `n` (no encoding) has no
        // counterpart and is dropped.
        let Value::Regex(p) = plain("!ruby/regexp /Process_/mixn") else {
            panic!()
        };
        assert_eq!(p.source(), "(?isx)Process_");
        assert!(p.is_match("PROCESS_"));
        assert_eq!(
            load("{ k: !ruby/regexp nope }", COMMENT),
            Err(ErrorKind::Invalid)
        );
        assert_eq!(
            load("{ k: !ruby/regexp /a(/ }", COMMENT),
            Err(ErrorKind::Invalid)
        );
        assert_eq!(
            load("k: !ruby/regexp /a/", FILE),
            Err(ErrorKind::DisallowedClass)
        );
    }

    #[test]
    fn symbols_are_strings_where_permitted() {
        assert_eq!(
            load("- :foo\n- :'bar'", FILE),
            Ok(Value::Array(vec![s("foo"), s("bar")]))
        );
        assert_eq!(load("k: :foo", COMMENT), Err(ErrorKind::DisallowedClass));
        assert_eq!(
            load("k: !ruby/symbol foo", COMMENT),
            Err(ErrorKind::DisallowedClass)
        );
    }

    #[test]
    fn dates_and_times_are_disallowed() {
        assert_eq!(load("k: 2001-01-01", FILE), Err(ErrorKind::DisallowedClass));
        assert_eq!(
            load("k: 2001-01-01 10:00:00", FILE),
            Err(ErrorKind::DisallowedClass)
        );
        // Psych refuses the class before it parses the date.
        assert_eq!(load("k: 2001-02-30", FILE), Err(ErrorKind::DisallowedClass));
        assert_eq!(
            load("k: '2001-01-01'", FILE),
            Ok(map(&[("k", s("2001-01-01"))]))
        );
    }

    #[test]
    fn builds_collections() {
        assert_eq!(
            load("{ a: [1, [2]], b: {c: x} }", COMMENT),
            Ok(map(&[
                (
                    "a",
                    Value::Array(vec![Value::Int(1), Value::Array(vec![Value::Int(2)])])
                ),
                ("b", map(&[("c", s("x"))])),
            ]))
        );
        assert_eq!(
            load("detectors:\n  Attribute:\n    enabled: false\n", FILE),
            Ok(map(&[(
                "detectors",
                map(&[("Attribute", map(&[("enabled", Value::Bool(false))]))])
            )]))
        );
    }

    #[test]
    fn a_later_duplicate_key_wins_in_the_first_position() {
        assert_eq!(
            load("{ a: 1, b: 2, a: 3 }", COMMENT),
            Ok(map(&[("a", Value::Int(3)), ("b", Value::Int(2))]))
        );
    }

    #[test]
    fn keys_are_strings() {
        assert_eq!(
            load("{ 1: a, true: b, ~: c }", COMMENT),
            Ok(map(&[("1", s("a")), ("true", s("b")), ("", s("c"))]))
        );
        assert_eq!(
            load("{max_calls:3}", COMMENT),
            Ok(map(&[("max_calls:3", Value::Null)]))
        );
    }

    #[test]
    fn an_empty_document_is_null() {
        assert_eq!(load("", FILE), Ok(Value::Null));
        assert_eq!(load("---\n", FILE), Ok(Value::Null));
        assert_eq!(load("# just a comment\n", FILE), Ok(Value::Null));
        assert_eq!(load("\u{feff}a: 1", FILE), Ok(map(&[("a", Value::Int(1))])));
    }

    #[test]
    fn reads_only_the_first_document() {
        assert_eq!(
            load("a: 1\n---\nb: [\n", FILE),
            Ok(map(&[("a", Value::Int(1))]))
        );
    }

    #[test]
    fn refuses_garbage_and_aliases() {
        assert_eq!(
            load("{ thats: a: bad: config }", COMMENT),
            Err(ErrorKind::Syntax)
        );
        assert_eq!(load("{ a: [b }", COMMENT), Err(ErrorKind::Syntax));
        assert_eq!(load("a: &x 1\nb: *x\n", FILE), Err(ErrorKind::Alias));
        // An anchor alone is fine.
        assert_eq!(
            load("{ a: &x 2 }", COMMENT),
            Ok(map(&[("a", Value::Int(2))]))
        );
    }

    #[test]
    fn syntax_errors_say_where() {
        let err = super::load("detectors:\n  FeatureEnvy:\n  enabled: [\n", FILE).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Syntax);
        assert!(
            err.message.ends_with("at line 4 column 1"),
            "{}",
            err.message
        );
        let err = super::load("a: &x 1\nb: *x\n", FILE).unwrap_err();
        assert!(err.message.contains("line 2"), "{}", err.message);
        let err = super::load("k: 2001-01-01", FILE).unwrap_err();
        assert_eq!(err.message, "Tried to load unspecified class: Date");
    }
}
