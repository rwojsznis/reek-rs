//! Dumps the gem-shaped AST of Ruby files, in the format of
//! `scripts/dump_ast.rb`, so the two can be diffed (`scripts/ast_diff.rb`).
//!
//! ```text
//! cargo run --example dump_ast -- [--lines|--ranges] [--comments] FILE...
//! cargo run --example dump_ast -- [--lines|--ranges] [--comments] -e CODE
//! ```
//!
//! With FILE arguments each file prints as `== FILE` and its dump, or
//! `!! <error>` when it does not parse. `tests/ast_parity.rs` includes this
//! file for `dump_source`.

use reek_rs::ast::{Child, Node};
use std::fmt::Write as _;
use std::process::ExitCode;

/// How much location each node prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// `(send nil :"x")`
    Plain,
    /// `(send@3 nil :"x")`
    Lines,
    /// `(send@3:10-11 nil :"x")`: first line and byte range.
    Ranges,
}

/// The dump of one source: the tree, then, with `comments`, one line per
/// node that has comments. An error is one `!! ` line.
pub(crate) fn dump_source(text: &str, origin: &str, mode: Mode, comments: bool) -> String {
    match reek_rs::source::parse(text, origin) {
        Ok(ast) => {
            let mut out = String::new();
            write_node(&ast.root, mode, &mut out);
            out.push('\n');
            if comments {
                write_comments(&ast.root, &mut out);
            }
            out
        }
        Err(e) => format!("!! {}\n", e.message),
    }
}

fn at(node: &Node, mode: Mode) -> String {
    match mode {
        Mode::Plain => String::new(),
        Mode::Lines => format!("@{}", node.loc.line),
        Mode::Ranges => format!("@{}:{}-{}", node.loc.line, node.loc.start, node.loc.end),
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn write_node(node: &Node, mode: Mode, out: &mut String) {
    out.push('(');
    out.push_str(node.kind.as_str());
    out.push_str(&at(node, mode));
    for child in &node.children {
        out.push(' ');
        match child {
            Child::Node(n) => write_node(n, mode, out),
            Child::Sym(s) => {
                out.push(':');
                out.push_str(&quote(s));
            }
            Child::Str(s) => out.push_str(&quote(s)),
            Child::Lit(s) => out.push_str(s),
            Child::Nil => out.push_str("nil"),
        }
    }
    out.push(')');
}

fn write_comments(node: &Node, out: &mut String) {
    if !node.comments.is_empty() {
        let texts: Vec<String> = node.comments.iter().map(|c| quote(&c.text)).collect();
        let _ = writeln!(
            out,
            "c {}{} [{}]",
            node.kind.as_str(),
            at(node, Mode::Ranges),
            texts.join(", ")
        );
    }
    for child in node.node_children() {
        write_comments(child, out);
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = Mode::Plain;
    if let Some(i) = args.iter().position(|a| a == "--lines") {
        args.remove(i);
        mode = Mode::Lines;
    }
    if let Some(i) = args.iter().position(|a| a == "--ranges") {
        args.remove(i);
        mode = Mode::Ranges;
    }
    let comments = args
        .iter()
        .position(|a| a == "--comments")
        .is_some_and(|i| {
            args.remove(i);
            true
        });
    if args.first().map(String::as_str) == Some("-e") {
        let Some(code) = args.get(1) else {
            eprintln!("usage: dump_ast [--lines|--ranges] [--comments] FILE... | -e CODE");
            return ExitCode::FAILURE;
        };
        print!("{}", dump_source(code, "string", mode, comments));
        return ExitCode::SUCCESS;
    }
    let mut out = String::new();
    for path in &args {
        let _ = writeln!(out, "== {path}");
        match std::fs::read(path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => out.push_str(&dump_source(&text, path, mode, comments)),
                Err(_) => out.push_str("!! invalid UTF-8\n"),
            },
            Err(e) => {
                let _ = writeln!(out, "!! {e}");
            }
        }
        if out.len() > 1 << 20 {
            print!("{out}");
            out.clear();
        }
    }
    print!("{out}");
    ExitCode::SUCCESS
}
