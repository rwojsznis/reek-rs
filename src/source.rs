//! Parsing one source into the gem-shaped AST.
//!
//! ref: lib/reek/source/source_code.rb

use crate::ast::{Ast, Child, Comment, Kind, Loc, Node, SourceFile, comments, lower};
use crate::errors::ReekError;
use ruby_prism::{Options, ParseResult, Version};
use std::sync::Arc;

/// The origin of a source read from standard input. ref: source_code.rb
pub const IO_IDENTIFIER: &str = "STDIN";
/// The origin of a source given as a string. ref: source_code.rb
pub const STRING_IDENTIFIER: &str = "string";

/// Parses `text` and returns the AST, with comments associated.
///
/// ref: source_code.rb#parse
///
/// Prism parses with the latest Ruby syntax. Code that only Ruby 3.3 accepts
/// (the syntax of the gem's parser, which a later Ruby rejects: a bare `it` in
/// a block with parameters, a block or keyword argument in `a[...]`) is
/// parsed again as Ruby 3.3.
///
/// # Errors
///
/// A syntax error Prism reports, as the gem's `Errors::SyntaxError`.
pub fn parse(text: &str, origin: &str) -> Result<Ast, ReekError> {
    // The gem's `Parser::Source::Buffer#raw_source=` turns CRLF into LF before
    // parsing; every offset, line and `loc.expression.source` is relative to
    // that text, so this one is too.
    let text = if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text.to_string()
    };
    let file = Arc::new(SourceFile {
        origin: origin.to_string(),
        text,
    });
    let result = ruby_prism::parse(file.text.as_bytes());
    let Some(error) = fatal_error(&result) else {
        return Ok(build(&result, file.clone()));
    };
    let line = error.location().start_line();
    let detail = format!(
        "{origin}:{line}: {}",
        String::from_utf8_lossy(error.message())
    );
    let ruby33 = Options::default().version(Version::CRuby3_3).build();
    let older = ruby_prism::parse_with_options(file.text.as_bytes(), &ruby33);
    if fatal_error(&older).is_none() {
        return Ok(build(&older, file.clone()));
    }
    Err(ReekError::syntax(origin, &detail))
}

/// Errors Prism reports and the gem's parser does not: where a keyword may
/// appear, and a numbered parameter in a nested block. The tree is complete,
/// so the source is examined as the gem examines it.
const NOT_SYNTAX_ERRORS_IN_THE_GEM: &[&[u8]] = &[
    b"Invalid yield",
    b"Invalid break",
    b"Invalid next",
    b"Invalid redo",
    b"Invalid retry without rescue",
    b"Invalid retry after else",
    b"Invalid retry after ensure",
    b"numbered parameter is already used in outer block",
];

/// The first error of a parse the gem would also reject.
fn fatal_error<'a>(result: &'a ParseResult<'_>) -> Option<ruby_prism::Diagnostic<'a>> {
    result
        .errors()
        .find(|e| !NOT_SYNTAX_ERRORS_IN_THE_GEM.contains(&e.message()))
}

/// The AST of a parse without errors.
fn build(result: &ParseResult<'_>, file: Arc<SourceFile>) -> Ast {
    let comment_list: Vec<Comment> = result
        .comments()
        .map(|c| {
            let loc = c.location();
            // The gem's `Comment#text` is the comment's whole source range:
            // trailing blanks kept, and a `=begin`/`=end` block with the line
            // break after `=end`, as Prism's range is.
            Comment {
                text: String::from_utf8_lossy(loc.as_slice()).into_owned(),
                loc: lower::loc_of(&file, &loc),
            }
        })
        .collect();
    let mut root = match lower::lower(result, &file) {
        Some(node) => node,
        // ref: source_code.rb#parse — `|| AST::Node.new(:empty)`
        None => Node::new(
            Kind::Empty,
            Vec::<Child>::new(),
            Loc::default(),
            file.clone(),
        ),
    };
    comments::associate(&mut root, &comment_list);
    Ast { root, file }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_becomes_lf_as_in_the_gem() {
        let ast = parse("a = 1\r\nb = 2 # two\r\n", "string").unwrap();
        assert_eq!(ast.file.text, "a = 1\nb = 2 # two\n");
        let second = ast.root.child(1).unwrap();
        assert_eq!(
            (second.loc.start, second.loc.end, second.line()),
            (6, 11, 2)
        );
    }

    #[test]
    fn falls_back_to_ruby_3_3_syntax() {
        // Ruby 3.4 rejects a bare `it` in a block with parameters; Ruby 3.3
        // (and the gem) call a method.
        let ast = parse("foo { |x| it }", "string").unwrap();
        assert_eq!(
            ast.root.sexp(),
            r#"(block (send nil :"foo") (args (arg :"x")) (send nil :"it"))"#
        );
    }

    #[test]
    fn a_syntax_error_reports_the_latest_parse() {
        let err = parse("def (", "string").unwrap_err();
        assert!(err.message.contains("syntax error"), "{}", err.message);
        assert!(
            err.long_message.contains("string:1: "),
            "{}",
            err.long_message
        );
    }

    #[test]
    fn no_code_is_an_empty_node() {
        assert_eq!(
            parse("# nothing\n", "string").unwrap().root.sexp(),
            "(empty)"
        );
    }
}
