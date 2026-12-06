//! An owned AST in the shape of the parser gem's, which is the shape every
//! detector in the gem was written against.
//!
//! ref: lib/reek/ast/node.rb
//!
//! Prism parses; `ast::lower` turns Prism's tree into this one (design
//! decision 1). Keeping the gem's node vocabulary means a detector ports line
//! for line: `exp.children[1]`, `each_node(:send, [:class])` and
//! `format_to_ruby` all keep their meaning.

use super::kind::Kind;
use std::borrow::Cow;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// One source buffer: its text and the name the gem calls its origin.
///
/// ref: lib/reek/source/source_code.rb#origin
#[derive(Debug)]
pub struct SourceFile {
    /// The name every warning reports as its `source`: a path, `STDIN` or
    /// `string`.
    pub origin: String,
    pub text: String,
}

/// A byte range in the source, and the lines it starts and ends on.
///
/// This is the gem's `loc.expression`. `line` is one-based.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Loc {
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub last_line: u32,
}

/// A source comment, with the `#` the gem keeps in `Comment#text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub text: String,
    pub loc: Loc,
}

/// One entry of a node's `children` array.
///
/// The gem's children are heterogeneous: nodes, symbols, strings, numbers and
/// `nil` mixed in one array. The variants keep that, so `children[1]` still
/// means what the gem's code says.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Child {
    Node(Node),
    /// A Ruby Symbol: a method, variable, constant or argument name.
    Sym(String),
    /// A Ruby String: the value of a `str` node.
    Str(String),
    /// A number (`int`, `float`, `rational`, `complex`, `numblock` arity, …)
    /// as its canonical Ruby `inspect` text.
    Lit(String),
    Nil,
}

impl Child {
    pub fn as_node(&self) -> Option<&Node> {
        match self {
            Child::Node(n) => Some(n),
            _ => None,
        }
    }

    /// The text of a Symbol or String child.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Child::Sym(s) | Child::Str(s) | Child::Lit(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Child::Nil)
    }
}

/// An AST node.
///
/// Equality and hashing are structural, over `kind` and `children` only, as
/// the gem's `Parser::AST::Node#==` and `#hash` are: two calls to `foo.bar` on
/// different lines are the same key. `DuplicateMethodCall` and
/// `RepeatedConditional` depend on that.
#[derive(Debug, Clone)]
pub struct Node {
    pub kind: Kind,
    pub children: Vec<Child>,
    pub loc: Loc,
    /// The comments the gem's `Parser::Source::Comment.associate` gives this
    /// node. See `ast::comments`.
    pub comments: Vec<Comment>,
    pub file: Arc<SourceFile>,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.children == other.children
    }
}

impl Eq for Node {}

impl Hash for Node {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.children.hash(state);
    }
}

/// A parsed buffer: the root node and the file it came from.
#[derive(Debug, Clone)]
pub struct Ast {
    pub root: Node,
    pub file: Arc<SourceFile>,
}

impl Node {
    pub fn new(kind: Kind, children: Vec<Child>, loc: Loc, file: Arc<SourceFile>) -> Node {
        Node {
            kind,
            children,
            loc,
            comments: Vec::new(),
            file,
        }
    }

    pub fn is(&self, kind: Kind) -> bool {
        self.kind == kind
    }

    /// The node at `children[i]`, or `None` for `nil`, a Symbol or a missing
    /// index.
    pub fn child(&self, i: usize) -> Option<&Node> {
        self.children.get(i).and_then(Child::as_node)
    }

    /// The text of the Symbol or String at `children[i]`.
    pub fn child_str(&self, i: usize) -> Option<&str> {
        self.children.get(i).and_then(Child::as_str)
    }

    /// The node children only, as the gem's `each_sexp`.
    pub fn node_children(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(Child::as_node)
    }

    /// The node at `children.last`, if that is a node.
    pub fn last_child(&self) -> Option<&Node> {
        self.children.last().and_then(Child::as_node)
    }

    /// ref: node.rb#line
    pub fn line(&self) -> u32 {
        self.loc.line
    }

    /// The source buffer's name. ref: node.rb#source
    pub fn source(&self) -> &str {
        &self.file.origin
    }

    /// The source text the node covers: `loc.expression.source`.
    pub fn text(&self) -> &str {
        self.file
            .text
            .get(self.loc.start as usize..self.loc.end as usize)
            .unwrap_or("")
    }

    /// ref: node.rb#full_comment
    pub fn full_comment(&self) -> String {
        join_comments(self.comments.iter())
    }

    /// The comments above the node's first line. ref: node.rb#leading_comment
    pub fn leading_comment(&self) -> String {
        let line = self.line();
        join_comments(self.comments.iter().filter(|c| c.loc.line < line))
    }

    /// The node as one line of Ruby, for warning messages.
    ///
    /// ref: node.rb#format_to_ruby
    pub fn format_to_ruby(&self) -> String {
        let lines: Vec<&str> = self.text().split('\n').map(str::trim).collect();
        match lines.as_slice() {
            [] => self.sexp(),
            [one] => (*one).to_string(),
            [a, b] => format!("{a}; {b}"),
            [first, .., last] => format!("{first} ... {last}"),
        }
    }

    /// Every node of one of `targets`, depth first, `self` included. A node
    /// whose type is in `ignoring` is not descended into, except `self`.
    ///
    /// ref: node.rb#each_node, #look_for, #look_for_recurse
    pub fn each_node(&self, targets: &[Kind], ignoring: &[Kind]) -> Vec<&Node> {
        let mut out = Vec::new();
        if targets.contains(&self.kind) {
            out.push(self);
            if ignoring.contains(&self.kind) {
                return out;
            }
        }
        for child in self.node_children() {
            child.look_for_recurse(targets, ignoring, &mut out);
        }
        out
    }

    fn look_for_recurse<'a>(
        &'a self,
        targets: &[Kind],
        ignoring: &[Kind],
        out: &mut Vec<&'a Node>,
    ) {
        if targets.contains(&self.kind) {
            out.push(self);
        }
        if ignoring.contains(&self.kind) {
            return;
        }
        for child in self.node_children() {
            child.look_for_recurse(targets, ignoring, out);
        }
    }

    /// ref: node.rb#contains_nested_node?
    pub fn contains_nested_node(&self, target: Kind) -> bool {
        !self.each_node(&[target], &[]).is_empty()
    }

    /// The node as the gem would `inspect` it, on one line:
    /// `(send nil :"puts" (str "nada"))`. Symbols and strings are JSON-quoted,
    /// so the format is unambiguous and `tests/ast_parity.rs` can compare it
    /// with the gem's dump byte for byte.
    pub fn sexp(&self) -> String {
        let mut out = String::new();
        self.write_sexp(&mut out, false);
        out
    }

    /// `sexp`, with each node's first line after its type: `(send@3 nil …)`.
    pub fn sexp_with_lines(&self) -> String {
        let mut out = String::new();
        self.write_sexp(&mut out, true);
        out
    }

    fn write_sexp(&self, out: &mut String, lines: bool) {
        out.push('(');
        out.push_str(self.kind.as_str());
        if lines {
            let _ = write!(out, "@{}", self.loc.line);
        }
        for child in &self.children {
            out.push(' ');
            match child {
                Child::Node(n) => n.write_sexp(out, lines),
                Child::Sym(s) => {
                    out.push(':');
                    out.push_str(&json_quote(s));
                }
                Child::Str(s) => out.push_str(&json_quote(s)),
                Child::Lit(s) => out.push_str(s),
                Child::Nil => out.push_str("nil"),
            }
        }
        out.push(')');
    }

    /// The node as `Parser::AST::Node#to_s` prints it: one line per node,
    /// indented, with Ruby's `inspect` of each Symbol and String. The gem's
    /// `name` of a node without a name of its own.
    ///
    /// ref: ast gem, lib/ast/node.rb#to_sexp, #fancy_type
    pub fn to_sexp(&self) -> String {
        let mut out = String::new();
        self.write_to_sexp(&mut out, 0);
        out
    }

    fn write_to_sexp(&self, out: &mut String, indent: usize) {
        out.push_str(&"  ".repeat(indent));
        out.push('(');
        out.push_str(&self.kind.as_str().replace('_', "-"));
        for child in &self.children {
            match child {
                Child::Node(n) => {
                    out.push('\n');
                    n.write_to_sexp(out, indent + 1);
                }
                Child::Sym(s) => {
                    out.push(' ');
                    out.push_str(&inspect_symbol(s));
                }
                Child::Str(s) => {
                    out.push(' ');
                    out.push_str(&inspect_string(s, false));
                }
                Child::Lit(s) => {
                    out.push(' ');
                    out.push_str(s);
                }
                Child::Nil => out.push_str(" nil"),
            }
        }
        out.push(')');
    }

    /// The gem's `name`, whose type depends on the node: a Symbol for most
    /// nodes, a String for constants and modules. Both come back as text.
    ///
    /// ref: every `def name` in lib/reek/ast/sexp_extensions/
    pub fn name(&self) -> Cow<'_, str> {
        use Kind as K;
        match self.kind {
            // DefNode, SymNode, VariableBase, ArgNodeBase: `children.first`.
            K::Def
            | K::Sym
            | K::Lvar
            | K::Lvasgn
            | K::Ivar
            | K::Ivasgn
            | K::Cvar
            | K::Cvasgn
            | K::Gvar
            | K::Arg
            | K::Optarg
            | K::Restarg
            | K::Kwarg
            | K::Kwoptarg
            | K::Kwrestarg
            | K::Blockarg
            | K::Shadowarg
            | K::ForwardArg
            | K::ForwardArgs
            | K::Kwnilarg => Cow::Borrowed(self.child_str(0).unwrap_or("")),
            // DefsNode, SendNode, Op_AsgnNode, CSendNode, CasgnNode: `children[1]`.
            K::Defs | K::Send | K::Csend | K::OpAsgn | K::Casgn => {
                Cow::Borrowed(self.child_str(1).unwrap_or(""))
            }
            K::Const => Cow::Owned(self.const_name()),
            K::Module | K::Class => Cow::Owned(self.child(0).map_or_default(Node::format_to_ruby)),
            K::SelfRef => Cow::Borrowed("self"),
            K::Super | K::Zsuper => Cow::Borrowed("super"),
            K::Lambda => Cow::Borrowed("lambda"),
            // ref: node.rb#name (`to_s`)
            _ => Cow::Owned(self.to_sexp()),
        }
    }
}

fn join_comments<'a>(comments: impl Iterator<Item = &'a Comment>) -> String {
    comments
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Ruby's `Symbol#inspect`: `:name` when the name reads back as a symbol
/// literal, else `:"..."`.
///
/// ref: Ruby's string.c#sym_inspect, symbol.c#rb_enc_symname_type
fn inspect_symbol(name: &str) -> String {
    if is_simple_symbol(name) {
        format!(":{name}")
    } else {
        // An ASCII-only Symbol is US-ASCII, so its control characters print
        // as `\xNN`; any other is UTF-8 and prints `\uNNNN`.
        format!(":{}", inspect_string(name, name.is_ascii()))
    }
}

/// Whether `:name` is a valid Symbol literal without quotes.
fn is_simple_symbol(name: &str) -> bool {
    const OPERATORS: &[&str] = &[
        "[]", "[]=", "**", "!", "!=", "!~", "+", "-", "+@", "-@", "*", "/", "%", "<", "<<", "<=",
        "<=>", ">", ">>", ">=", "==", "===", "=~", "&", "|", "^", "~", "`",
    ];
    if OPERATORS.contains(&name) {
        return true;
    }
    if let Some(rest) = name.strip_prefix('$') {
        return is_special_global_name(rest) || is_identifier(rest);
    }
    if let Some(rest) = name.strip_prefix("@@").or_else(|| name.strip_prefix('@')) {
        return is_identifier(rest);
    }
    // A local or constant name, which may end in `?`, `!` or `=`.
    let stem = name
        .strip_suffix(['?', '!', '='])
        .filter(|stem| !stem.is_empty())
        .unwrap_or(name);
    is_identifier(stem)
}

/// `~`, `$`, `0`, `-w`, `12`, …: the names after `$` of Ruby's special
/// global variables. ref: symbol.c#is_special_global_name
fn is_special_global_name(rest: &str) -> bool {
    const PUNCT: &str = "~*$?!@/\\;,.=:<>\"&`'+0";
    let mut chars = rest.chars();
    match chars.next() {
        Some('-') => chars.next().is_some_and(is_ident_char) && chars.next().is_none(),
        Some(c) if PUNCT.contains(c) => chars.next().is_none(),
        Some(c) if c.is_ascii_digit() => rest.chars().all(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// A letter, digit, `_` or any non-ASCII character. ref: symbol.c#is_identchar
fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii()
}

fn is_identifier(s: &str) -> bool {
    s.chars().next().is_some_and(|c| !c.is_ascii_digit()) && s.chars().all(is_ident_char)
}

/// Ruby's `String#inspect` of a UTF-8 String, or of a US-ASCII one when
/// `ascii` is set.
///
/// ref: Ruby's string.c#rb_str_inspect
fn inspect_string(s: &str, ascii: bool) -> String {
    let mut out = String::from("\"");
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '#' if matches!(chars.peek(), Some('{' | '$' | '@')) => out.push_str("\\#"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0c}' => out.push_str("\\f"),
            '\u{0b}' => out.push_str("\\v"),
            '\u{08}' => out.push_str("\\b"),
            '\u{07}' => out.push_str("\\a"),
            '\u{1b}' => out.push_str("\\e"),
            // Onigmo's non-printable characters, approximated by the
            // control characters and the line and paragraph separators.
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                let code = u32::from(c);
                if ascii {
                    out.push_str(&format!("\\x{code:02X}"));
                } else if code > 0xFFFF {
                    out.push_str(&format!("\\u{{{code:X}}}"));
                } else {
                    out.push_str(&format!("\\u{code:04X}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> Arc<SourceFile> {
        Arc::new(SourceFile {
            origin: "string".into(),
            text: text.into(),
        })
    }

    fn loc(start: u32, end: u32, line: u32) -> Loc {
        Loc {
            start,
            end,
            line,
            last_line: line,
        }
    }

    fn call(f: &Arc<SourceFile>, name: &str, start: u32, end: u32, line: u32) -> Node {
        Node::new(
            Kind::Send,
            vec![Child::Nil, Child::Sym(name.into())],
            loc(start, end, line),
            f.clone(),
        )
    }

    #[test]
    fn equality_ignores_location() {
        let f = file("foo\nfoo\n");
        assert_eq!(call(&f, "foo", 0, 3, 1), call(&f, "foo", 4, 7, 2));
        assert_ne!(call(&f, "foo", 0, 3, 1), call(&f, "bar", 0, 3, 1));
    }

    #[test]
    fn format_to_ruby_folds_lines() {
        let f = file("a(\n  1,\n  2\n)");
        let n = Node::new(Kind::Send, vec![], loc(0, 13, 1), f.clone());
        assert_eq!(n.format_to_ruby(), "a( ... )");
        let f = file("a(\n1)");
        let n = Node::new(Kind::Send, vec![], loc(0, 5, 1), f);
        assert_eq!(n.format_to_ruby(), "a(; 1)");
    }

    #[test]
    fn each_node_skips_ignored_subtrees_but_not_self() {
        let f = file("");
        let inner = call(&f, "x", 0, 0, 1);
        let klass = Node::new(
            Kind::Class,
            vec![Child::Node(inner.clone())],
            loc(0, 0, 1),
            f.clone(),
        );
        let root = Node::new(
            Kind::Begin,
            vec![Child::Node(klass.clone()), Child::Node(inner)],
            loc(0, 0, 1),
            f,
        );
        assert_eq!(root.each_node(&[Kind::Send], &[Kind::Class]).len(), 1);
        assert_eq!(root.each_node(&[Kind::Send], &[]).len(), 2);
        assert_eq!(klass.each_node(&[Kind::Send], &[Kind::Class]).len(), 1);
    }

    /// ref: the gem's `name` of a `splat`, `dsym` or `str` attribute
    /// argument, e.g. in `attr_writer(*FIELDS)`.
    #[test]
    fn to_sexp_is_the_ast_gems_to_s() {
        let ast =
            crate::source::parse("attr_writer(*FIELDS, :\"a#{1}\", \"b\", 1.5)", "string").unwrap();
        let args: Vec<String> = ast
            .root
            .args()
            .iter()
            .map(|a| a.name().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "(splat\n  (const nil :FIELDS))",
                "(dsym\n  (str \"a\")\n  (begin\n    (int 1)))",
                "(str \"b\")",
                "(float 1.5)",
            ]
        );
        let ast = crate::source::parse("x += 1", "string").unwrap();
        assert_eq!(ast.root.to_sexp(), "(op-asgn\n  (lvasgn :x) :+\n  (int 1))");
    }

    /// Ruby's `Symbol#inspect`, as `ruby -e 'p name.to_sym'` prints it.
    #[test]
    fn symbols_inspect_as_ruby_does() {
        let cases: &[(&str, &str)] = &[
            ("foo", ":foo"),
            ("foo?", ":foo?"),
            ("foo!", ":foo!"),
            ("foo=", ":foo="),
            ("Foo?", ":Foo?"),
            ("_", ":_"),
            ("[]=", ":[]="),
            ("<=>", ":<=>"),
            ("+@", ":+@"),
            ("`", ":`"),
            ("$foo", ":$foo"),
            ("$1", ":$1"),
            ("$12", ":$12"),
            ("$~", ":$~"),
            ("$$", ":$$"),
            ("$-w", ":$-w"),
            ("$-", ":\"$-\""),
            ("$-ww", ":\"$-ww\""),
            ("$1a", ":\"$1a\""),
            ("$a=", ":\"$a=\""),
            ("@a", ":@a"),
            ("@@a", ":@@a"),
            ("@_", ":@_"),
            ("@1", ":\"@1\""),
            ("@a=", ":\"@a=\""),
            ("@@a=", ":\"@@a=\""),
            ("@", ":\"@\""),
            ("foo?=", ":\"foo?=\""),
            ("foo=bar", ":\"foo=bar\""),
            ("é=", ":é="),
            ("1a", ":\"1a\""),
            ("=", ":\"=\""),
            ("!@", ":\"!@\""),
            ("", ":\"\""),
            ("foo bar", ":\"foo bar\""),
            ("a\"b", ":\"a\\\"b\""),
            ("#{a}", ":\"\\#{a}\""),
            ("#a", ":\"#a\""),
            ("\u{1}", ":\"\\x01\""),
            ("\u{7f}", ":\"\\x7F\""),
            ("\u{1b}", ":\"\\e\""),
            ("é b", ":\"é b\""),
        ];
        for (name, inspected) in cases {
            assert_eq!(inspect_symbol(name), *inspected, "{name:?}");
        }
    }

    /// Ruby's `String#inspect` of a UTF-8 String.
    #[test]
    fn strings_inspect_as_ruby_does() {
        let cases: &[(&str, &str)] = &[
            ("a\"b\\c", "\"a\\\"b\\\\c\""),
            ("#{x}#$x#@x#x#", "\"\\#{x}\\#$x\\#@x#x#\""),
            (
                "\n\r\t\u{c}\u{b}\u{8}\u{7}\u{1b}",
                "\"\\n\\r\\t\\f\\v\\b\\a\\e\"",
            ),
            (
                "\u{1}\u{7f}\u{0}\u{85}\u{2028}",
                "\"\\u0001\\u007F\\u0000\\u0085\\u2028\"",
            ),
            (
                "é\u{a0}\u{200b}\u{1F600}\u{ad}",
                "\"é\u{a0}\u{200b}\u{1F600}\u{ad}\"",
            ),
        ];
        for (s, inspected) in cases {
            assert_eq!(inspect_string(s, false), *inspected, "{s:?}");
        }
    }

    #[test]
    fn sexp_matches_the_gem_dump_format() {
        let f = file("");
        let n = Node::new(
            Kind::Send,
            vec![
                Child::Nil,
                Child::Sym("puts".into()),
                Child::Node(Node::new(
                    Kind::Str,
                    vec![Child::Str("na\"da".into())],
                    loc(0, 0, 2),
                    f.clone(),
                )),
            ],
            loc(0, 0, 1),
            f,
        );
        assert_eq!(n.sexp(), r#"(send nil :"puts" (str "na\"da"))"#);
        assert_eq!(
            n.sexp_with_lines(),
            r#"(send@1 nil :"puts" (str@2 "na\"da"))"#
        );
    }
}
