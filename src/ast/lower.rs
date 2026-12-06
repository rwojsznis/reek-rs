//! Prism's tree, lowered to the parser gem's (design decision 1).
//!
//! This is a port of prism's own translator to the parser gem's AST,
//! `Prism::Translation::Parser::Compiler` (prism 2.1,
//! lib/prism/translation/parser/compiler.rb), together with the parts of
//! `Parser::Builders::Default` (parser 3.3, lib/parser/builders/default.rb)
//! that it calls. Each `visit_*`-like function keeps the translator's logic;
//! each builder function keeps the builder's, including how it computes
//! `loc.expression`, which is the only part of a source map the port keeps.
//!
//! The builder flags are reek's: `emit_lambda = true`, every other `emit_*`
//! flag at its legacy default. So a single block parameter is an `arg` (no
//! `procarg0`), keyword arguments are a `hash` (no `kwargs`), `a[1]` is a
//! `send` of `:[]` (no `index`), `def f(...)` has `(forward_args)` and
//! `__ENCODING__` is `(const (const nil :Encoding) :UTF_8)`.
//!
//! Departures from the parser gem (see docs/accepted-diffs.md):
//! - the Ruby 3.4 implicit block parameter `it` reads as `(lvar :it)`, where
//!   parser 3.3 has `(send nil :it)` (accepted diff 17);
//! - syntax parser 3.3 rejects but Prism accepts gets the translator's tree
//!   (18);
//! - a heredoc inside a squiggly heredoc's interpolation appears once, where
//!   parser 3.3's lexer repeats it (19);
//! - a constant with a non-ASCII capital is a `casgn`, as Ruby reads it (20);
//! - invalid UTF-8 in a string literal is kept as `\xHH` escapes, so such
//!   literals stay as distinct as the gem's byte strings (`string_value`).
//!
//! A location the gem has no `expression` for (the inner `Encoding` const of
//! `__ENCODING__`, the `args` of `def foo` without parentheses) is
//! `Loc::default()`: line 0, which no real location has.

use super::kind::Kind;
use super::node::{Child, Loc, Node, SourceFile};
use ruby_prism as pm;
use std::sync::Arc;

/// A byte range `[start, end)` in the source.
type R = (u32, u32);

/// The gem-shaped tree for a parse result, or `None` for a source with no
/// code.
pub fn lower(result: &ruby_prism::ParseResult<'_>, file: &Arc<SourceFile>) -> Option<Node> {
    let root = result.node();
    let program = root.as_program_node()?;
    let mut lowerer = Lowerer::new(file);
    lowerer.statements(Some(program.statements()))
}

/// A Prism location as a `Loc`.
pub fn loc_of(_file: &SourceFile, loc: &ruby_prism::Location<'_>) -> Loc {
    let line = u32::try_from(loc.start_line()).unwrap_or(0);
    Loc {
        start: loc.start(),
        end: loc.end(),
        line,
        last_line: u32::try_from(loc.end_line()).unwrap_or(0),
    }
}

/// The values `*`, `**`, `&` and `...` can be forwarded in the current
/// method. ref: compiler.rb#find_forwarding
#[derive(Debug, Clone, Copy, Default)]
struct Forwarding {
    rest: bool,
    kwrest: bool,
}

/// One part of a heredoc: a Prism node, or the single string part that
/// `StringNode#to_interpolated` makes of a heredoc without interpolation.
enum HeredocPart<'pr> {
    Prism(pm::Node<'pr>),
    Content { loc: R, unescaped: &'pr [u8] },
}

struct Lowerer<'f> {
    file: &'f Arc<SourceFile>,
    /// The offset each line starts at; `line_starts[0] == 0`.
    line_starts: Vec<u32>,
    forwarding: Forwarding,
    in_destructure: bool,
    in_pattern: bool,
}

fn r(loc: &pm::Location<'_>) -> R {
    (loc.start(), loc.end())
}

fn node_r(node: &pm::Node<'_>) -> R {
    r(&node.location())
}

fn join(a: R, b: R) -> R {
    (a.0.min(b.0), a.1.max(b.1))
}

/// `a.join(b)` where either side may be missing.
fn join_opt(a: Option<R>, b: Option<R>) -> Option<R> {
    match (a, b) {
        (Some(a), Some(b)) => Some(join(a, b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// `loc.expression` of a node, `None` where the gem has none.
fn expr(node: &Node) -> Option<R> {
    (node.loc.line != 0).then_some((node.loc.start, node.loc.end))
}

fn expr_opt(node: Option<&Node>) -> Option<R> {
    node.and_then(expr)
}

/// `join_exprs(parts.first, parts.last)`.
fn span(parts: &[Node]) -> Option<R> {
    join_opt(expr_opt(parts.first()), expr_opt(parts.last()))
}

fn span_children(parts: &[Child]) -> Option<R> {
    join_opt(
        parts.first().and_then(Child::as_node).and_then(expr),
        parts.last().and_then(Child::as_node).and_then(expr),
    )
}

fn opt(node: Option<Node>) -> Child {
    node.map_or(Child::Nil, Child::Node)
}

fn nodes(list: Vec<Node>) -> Vec<Child> {
    list.into_iter().map(Child::Node).collect()
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The value of a string literal. Invalid UTF-8 bytes are kept as `\xHH`
/// escapes rather than U+FFFD: the gem keeps the bytes, so `"\xE7"` and
/// `"\xA9"` are different nodes, and structural equality
/// (`DuplicateMethodCall`, `RepeatedConditional`) must not merge them.
fn string_value(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for b in chunk.invalid() {
            let _ = write!(out, "\\x{b:02X}");
        }
    }
    out
}

fn name_of(id: &pm::ConstantId<'_>) -> String {
    lossy(id.as_slice())
}

/// `String#lines`: split after each newline, keeping it.
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|&b| b == b'\n').collect()
}

fn starts_with_any(bytes: &[u8], prefixes: &[&[u8]]) -> bool {
    prefixes.iter().any(|p| bytes.starts_with(p))
}

/// `line[/(\\)*\n$/, 1]&.length&.odd?`: the group keeps one repetition, so
/// this is "a backslash before the newline".
fn ends_with_backslash_newline(line: &[u8]) -> bool {
    line.ends_with(b"\\\n")
}

/// `line[/(\\*)\r?\n$/, 1]&.length&.odd?`: an odd run of backslashes before
/// the line break, which continues the line.
fn ends_with_continuation(line: &[u8]) -> bool {
    let Some(rest) = line.strip_suffix(b"\n") else {
        return false;
    };
    let rest = rest.strip_suffix(b"\r").unwrap_or(rest);
    trailing_backslashes(rest) % 2 == 1
}

fn trailing_backslashes(bytes: &[u8]) -> usize {
    bytes.iter().rev().take_while(|&&b| b == b'\\').count()
}

/// `line.scan(/(\\*)n/).count { |(b)| b.length.odd? }`: the `\n` escapes.
fn count_newline_escapes(line: &[u8]) -> usize {
    (0..line.len())
        .filter(|&i| line[i] == b'n' && trailing_backslashes(&line[..i]) % 2 == 1)
        .count()
}

/// `line.match?(/(?:\A|[^\\])(?:\\\\)*\\n\z/)`: the line ends in a `\n`
/// escape.
fn ends_with_newline_escape(line: &[u8]) -> bool {
    line.strip_suffix(b"n")
        .is_some_and(|rest| trailing_backslashes(rest) % 2 == 1)
}

/// Ruby's `Integer#inspect` of an unsigned magnitude given as base 2**32
/// digits, least significant first.
fn decimal(digits: &[u32]) -> String {
    let mut d: Vec<u32> = digits.to_vec();
    while d.last() == Some(&0) {
        d.pop();
    }
    if d.is_empty() {
        return "0".into();
    }
    let mut chunks = Vec::new();
    while !d.is_empty() {
        let mut rem: u64 = 0;
        for x in d.iter_mut().rev() {
            let cur = (rem << 32) | u64::from(*x);
            // `cur / 1e9 < 2**32` because `rem < 1e9`.
            *x = u32::try_from(cur / 1_000_000_000).unwrap_or(u32::MAX);
            rem = cur % 1_000_000_000;
        }
        chunks.push(rem);
        while d.last() == Some(&0) {
            d.pop();
        }
    }
    let mut out = String::new();
    for (i, chunk) in chunks.iter().rev().enumerate() {
        if i == 0 {
            out.push_str(&chunk.to_string());
        } else {
            out.push_str(&format!("{chunk:09}"));
        }
    }
    out
}

fn integer_text(value: &pm::Integer<'_>) -> String {
    decimal(value.to_u32_digits().1)
}

/// Ruby's `Float#inspect`. ref: numeric.c#flo_to_s
fn ruby_float(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-Infinity" } else { "Infinity" }.into();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value == 0.0 {
        return format!("{sign}0.0");
    }
    // `{:e}` gives the shortest digits that round-trip, as Ruby's dtoa does.
    let sci = format!("{:e}", value.abs());
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let decpt = exponent.parse::<i32>().unwrap_or(0) + 1;
    let len = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    if decpt > 0 && decpt <= 15 {
        let point = usize::try_from(decpt).unwrap_or(0);
        if len <= decpt {
            let zeros = "0".repeat(usize::try_from(decpt - len).unwrap_or(0));
            format!("{sign}{digits}{zeros}.0")
        } else {
            format!("{sign}{}.{}", &digits[..point], &digits[point..])
        }
    } else if decpt <= 0 && decpt > -4 {
        let zeros = "0".repeat(usize::try_from(-decpt).unwrap_or(0));
        format!("{sign}0.{zeros}{digits}")
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let exp = decpt - 1;
        let exp_sign = if exp < 0 { '-' } else { '+' };
        format!("{sign}{first}.{rest}e{exp_sign}{:02}", exp.abs())
    }
}

impl<'f> Lowerer<'f> {
    fn new(file: &'f Arc<SourceFile>) -> Self {
        let mut line_starts = vec![0];
        for (i, b) in file.text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(u32::try_from(i + 1).unwrap_or(u32::MAX));
            }
        }
        Lowerer {
            file,
            line_starts,
            forwarding: Forwarding::default(),
            in_destructure: false,
            in_pattern: false,
        }
    }

    // ----- infrastructure ------------------------------------------------

    fn line_of(&self, pos: u32) -> u32 {
        u32::try_from(self.line_starts.partition_point(|&s| s <= pos)).unwrap_or(0)
    }

    fn loc(&self, range: Option<R>) -> Loc {
        match range {
            None => Loc::default(),
            Some((start, end)) => Loc {
                start,
                end,
                line: self.line_of(start),
                last_line: self.line_of(end),
            },
        }
    }

    fn n(&self, kind: Kind, children: Vec<Child>, range: Option<R>) -> Node {
        Node::new(kind, children, self.loc(range), self.file.clone())
    }

    fn bytes(&self, range: R) -> &'f [u8] {
        self.file
            .text
            .as_bytes()
            .get(range.0 as usize..range.1 as usize)
            .unwrap_or(&[])
    }

    fn slice(&self, range: R) -> String {
        lossy(self.bytes(range))
    }

    fn src(&self) -> &'f [u8] {
        self.file.text.as_bytes()
    }

    /// Runs `f` with the compiler's options changed, as `copy_compiler`.
    fn with<T>(
        &mut self,
        forwarding: Option<Forwarding>,
        in_destructure: Option<bool>,
        in_pattern: Option<bool>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = (self.forwarding, self.in_destructure, self.in_pattern);
        if let Some(v) = forwarding {
            self.forwarding = v;
        }
        if let Some(v) = in_destructure {
            self.in_destructure = v;
        }
        if let Some(v) = in_pattern {
            self.in_pattern = v;
        }
        let out = f(self);
        (self.forwarding, self.in_destructure, self.in_pattern) = saved;
        out
    }

    /// A semicolon between `start` and `end`, past blanks only.
    /// ref: compiler.rb#srange_semicolon
    fn semicolon(&self, start: u32, end: Option<u32>) -> Option<R> {
        let src = self.src();
        let end = end.map_or(src.len(), |e| e as usize).min(src.len());
        let mut i = start as usize;
        // The translator's `/\A\s*;/` also skips newlines; the gem's grammar
        // reads a newline as the `then`, which has no location.
        while i < end && matches!(src[i], b' ' | b'\t' | b'\r' | 0x0b | 0x0c) {
            i += 1;
        }
        (i < end && src[i] == b';').then(|| {
            let at = u32::try_from(i).unwrap_or(u32::MAX);
            (at, at + 1)
        })
    }

    fn visit_opt(&mut self, node: Option<pm::Node<'_>>) -> Option<Node> {
        node.and_then(|n| self.visit(&n))
    }

    fn visit_all(&mut self, list: &pm::NodeList<'_>) -> Vec<Node> {
        list.iter().filter_map(|n| self.visit(&n)).collect()
    }

    fn visit_vec(&mut self, list: &[pm::Node<'_>]) -> Vec<Node> {
        list.iter().filter_map(|n| self.visit(n)).collect()
    }

    // ----- builder: location maps (expression only) ------------------------

    /// ref: default.rb#collection_map
    fn collection(begin: Option<R>, parts: Option<R>, end: Option<R>) -> Option<R> {
        match (begin, end) {
            (Some(b), Some(e)) => Some(join(b, e)),
            _ => parts.or(begin).or(end),
        }
    }

    /// ref: default.rb#keyword_map
    fn keyword_map(keyword: R, args: &[Child], end: Option<R>) -> R {
        let end_l = if let Some(e) = end {
            Some(e)
        } else if let Some(Child::Node(last)) = args.last() {
            expr(last)
        } else if args.len() > 1 {
            args.get(args.len() - 2)
                .and_then(Child::as_node)
                .and_then(expr)
        } else {
            None
        };
        join(keyword, end_l.unwrap_or(keyword))
    }

    /// ref: default.rb#send_map
    fn send_map(
        receiver: Option<&Node>,
        selector: Option<R>,
        end: Option<R>,
        args: &[Node],
    ) -> Option<R> {
        let begin_l = match receiver {
            Some(recv) => expr(recv),
            None => selector,
        };
        let end_l = end.or_else(|| expr_opt(args.last())).or(selector);
        join_opt(begin_l, end_l)
    }

    // ----- builder: nodes ----------------------------------------------------

    /// ref: default.rb#string_internal
    fn string_internal(&self, value: &[u8], range: R) -> Node {
        self.n(
            Kind::Str,
            vec![Child::Str(string_value(value))],
            Some(range),
        )
    }

    /// ref: default.rb#string_compose
    fn string_compose(&self, begin: Option<R>, mut parts: Vec<Node>, end: Option<R>) -> Node {
        if collapse_string_parts(&parts) {
            if begin.is_none() && end.is_none() {
                return parts.remove(0);
            }
            let range = self.string_map(begin, &parts, end);
            let children = parts.remove(0).children;
            self.n(Kind::Str, children, range)
        } else {
            let range = self.string_map(begin, &parts, end);
            self.n(Kind::Dstr, nodes(parts), range)
        }
    }

    /// ref: default.rb#string_map
    fn string_map(&self, begin: Option<R>, parts: &[Node], end: Option<R>) -> Option<R> {
        match begin {
            Some(b) if self.bytes(b).starts_with(b"<<") => Some(b),
            _ => Self::collection(begin, span(parts), end),
        }
    }

    /// ref: default.rb#xstring_compose
    fn xstring_compose(&self, begin: Option<R>, parts: Vec<Node>, end: Option<R>) -> Node {
        let range = self.string_map(begin, &parts, end);
        self.n(Kind::Xstr, nodes(parts), range)
    }

    /// ref: default.rb#symbol_compose
    fn symbol_compose(&self, begin: Option<R>, mut parts: Vec<Node>, end: Option<R>) -> Node {
        if collapse_string_parts(&parts) {
            let part = parts.remove(0);
            let value = part.child_str(0).unwrap_or("").to_string();
            let range = Self::collection(begin, expr(&part), end);
            self.n(Kind::Sym, vec![Child::Sym(value)], range)
        } else {
            let range = Self::collection(begin, span(&parts), end);
            self.n(Kind::Dsym, nodes(parts), range)
        }
    }

    /// ref: default.rb#regexp_compose, #regexp_options
    fn regexp_compose(&self, opening: R, mut parts: Vec<Node>, closing: R) -> Node {
        let options_r = ((closing.0 + 1).min(closing.1), closing.1);
        let mut flags: Vec<u8> = self.bytes(options_r).to_vec();
        flags.sort_unstable();
        flags.dedup();
        let options = self.n(
            Kind::Regopt,
            flags
                .iter()
                .map(|&f| Child::Sym(char::from(f).to_string()))
                .collect(),
            Some(options_r),
        );
        let range = join(opening, options_r);
        parts.push(options);
        self.n(Kind::Regexp, nodes(parts), Some(range))
    }

    /// ref: default.rb#array
    fn array(&self, begin: Option<R>, elements: Vec<Node>, end: Option<R>) -> Node {
        let range = Self::collection(begin, span(&elements), end);
        self.n(Kind::Array, nodes(elements), range)
    }

    /// ref: default.rb#associate
    fn associate(&self, begin: Option<R>, pairs: Vec<Node>, end: Option<R>) -> Node {
        let range = Self::collection(begin, span(&pairs), end);
        self.n(Kind::Hash, nodes(pairs), range)
    }

    /// ref: default.rb#pair_keyword
    fn pair_keyword(&self, value: &[u8], key_range: R, val: Node) -> Node {
        let key_l = (key_range.0, key_range.1.saturating_sub(1).max(key_range.0));
        let key = self.n(Kind::Sym, vec![Child::Sym(lossy(value))], Some(key_l));
        let range = join_opt(Some(key_range), expr(&val));
        self.n(Kind::Pair, vec![Child::Node(key), Child::Node(val)], range)
    }

    /// ref: default.rb#pair_quoted
    fn pair_quoted(&self, begin: R, parts: Vec<Node>, end: R, val: Node) -> Node {
        let quote_l = (end.1.saturating_sub(2), end.1.saturating_sub(1));
        let range = join_opt(Some(begin), expr(&val));
        let key = self.symbol_compose(Some(begin), parts, Some(quote_l));
        self.n(Kind::Pair, vec![Child::Node(key), Child::Node(val)], range)
    }

    /// ref: default.rb#binary_op_map users: pair, logical_op, match_*, masgn
    fn binary(&self, kind: Kind, left: Node, right: Node) -> Node {
        let range = join_opt(expr(&left), expr(&right));
        self.n(kind, vec![Child::Node(left), Child::Node(right)], range)
    }

    /// ref: default.rb#unary_op_map users: splat, kwsplat, block_pass
    fn unary(&self, kind: Kind, op: R, arg: Option<Node>) -> Node {
        let range = join_opt(Some(op), expr_opt(arg.as_ref()));
        match arg {
            Some(a) => self.n(kind, vec![Child::Node(a)], range),
            None if kind == Kind::Splat => self.n(kind, vec![], range),
            None => self.n(kind, vec![Child::Nil], range),
        }
    }

    /// ref: default.rb#range_inclusive, #range_exclusive, #range_map
    fn range(&self, kind: Kind, left: Option<Node>, op: R, right: Option<Node>) -> Node {
        let range = match (expr_opt(left.as_ref()), expr_opt(right.as_ref())) {
            (Some(l), Some(r)) => join(l, r),
            (Some(l), None) => join(l, op),
            (None, Some(r)) => join(op, r),
            (None, None) => op,
        };
        self.n(kind, vec![opt(left), opt(right)], Some(range))
    }

    /// A node of `kind` whose only child is the token's text as a Symbol.
    fn token_sym(&self, kind: Kind, range: R) -> Node {
        self.n(kind, vec![Child::Sym(self.slice(range))], Some(range))
    }

    /// ref: default.rb#assignable
    fn assignable(mut node: Node) -> Node {
        node.kind = match node.kind {
            Kind::Cvar => Kind::Cvasgn,
            Kind::Ivar => Kind::Ivasgn,
            Kind::Gvar => Kind::Gvasgn,
            Kind::Const => Kind::Casgn,
            Kind::Ident | Kind::Lvar => Kind::Lvasgn,
            other => other,
        };
        node
    }

    /// ref: default.rb#assign
    fn assign(&self, mut lhs: Node, rhs: Option<Node>) -> Node {
        let range = join_opt(expr(&lhs), expr_opt(rhs.as_ref()));
        lhs.children.push(opt(rhs));
        lhs.loc = self.loc(range);
        lhs
    }

    /// ref: default.rb#op_assign
    fn op_assign(&self, lhs: Node, op: &[u8], rhs: Option<Node>) -> Node {
        let range = join_opt(expr(&lhs), expr_opt(rhs.as_ref()));
        match op {
            b"&&" => self.n(Kind::AndAsgn, vec![Child::Node(lhs), opt(rhs)], range),
            b"||" => self.n(Kind::OrAsgn, vec![Child::Node(lhs), opt(rhs)], range),
            _ => self.n(
                Kind::OpAsgn,
                vec![Child::Node(lhs), Child::Sym(lossy(op)), opt(rhs)],
                range,
            ),
        }
    }

    /// ref: default.rb#call_method
    fn call_method(
        &self,
        receiver: Option<Node>,
        csend: bool,
        selector: Option<(String, R)>,
        end: Option<R>,
        args: Vec<Node>,
    ) -> Node {
        let kind = if csend { Kind::Csend } else { Kind::Send };
        let sel_r = selector.as_ref().map(|s| s.1);
        let range = Self::send_map(receiver.as_ref(), sel_r, end, &args);
        let name = selector.map_or_else(|| "call".to_string(), |s| s.0);
        let mut children = vec![opt(receiver), Child::Sym(name)];
        children.extend(nodes(args));
        self.n(kind, children, range)
    }

    /// ref: default.rb#attr_asgn
    fn attr_asgn(&self, receiver: Option<Node>, csend: bool, selector: R) -> Node {
        let kind = if csend { Kind::Csend } else { Kind::Send };
        let range = Self::send_map(receiver.as_ref(), Some(selector), None, &[]);
        let name = format!("{}=", self.slice(selector));
        self.n(kind, vec![opt(receiver), Child::Sym(name)], range)
    }

    /// ref: default.rb#index, #index_asgn (with `emit_index = false`)
    fn index(&self, receiver: Option<Node>, name: &str, args: Vec<Node>, rbrack: R) -> Node {
        let range = join_opt(expr_opt(receiver.as_ref()), Some(rbrack));
        let mut children = vec![opt(receiver), Child::Sym(name.into())];
        children.extend(nodes(args));
        self.n(Kind::Send, children, range)
    }

    /// ref: default.rb#not_op
    fn not_op(&self, not_t: R, begin: Option<R>, receiver: Option<Node>, end: Option<R>) -> Node {
        match receiver {
            None => {
                let nil_node = self.n(Kind::Begin, vec![], Self::collection(begin, None, end));
                let range = join_opt(Some(not_t), expr(&nil_node));
                self.n(
                    Kind::Send,
                    vec![Child::Node(nil_node), Child::Sym("!".into())],
                    range,
                )
            }
            Some(recv) => {
                let range = join_opt(Some(not_t), end.or_else(|| expr(&recv)));
                self.n(
                    Kind::Send,
                    vec![
                        Child::Node(check_condition(recv, self)),
                        Child::Sym("!".into()),
                    ],
                    range,
                )
            }
        }
    }

    /// ref: default.rb#match_op
    fn match_op(&self, receiver: Node, arg: Option<Node>) -> Node {
        let range = join_opt(expr(&receiver), expr_opt(arg.as_ref()));
        // A regexp of string parts only is static, so its named groups
        // become locals. ref: default.rb#static_regexp_node
        let is_static = receiver.is(Kind::Regexp)
            && receiver
                .node_children()
                .all(|c| c.is(Kind::Str) || c.is(Kind::Regopt));
        if is_static {
            self.n(
                Kind::MatchWithLvasgn,
                vec![Child::Node(receiver), opt(arg)],
                range,
            )
        } else {
            self.n(
                Kind::Send,
                vec![Child::Node(receiver), Child::Sym("=~".into()), opt(arg)],
                range,
            )
        }
    }

    /// ref: default.rb#keyword_cmd
    fn keyword_cmd(&self, kind: Kind, keyword: R, end: Option<R>, args: Vec<Node>) -> Node {
        let children = nodes(args);
        let range = Self::keyword_map(keyword, &children, end);
        self.n(kind, children, Some(range))
    }

    /// ref: default.rb#condition. The arguments are the builder's.
    #[allow(clippy::too_many_arguments)]
    fn condition(
        &self,
        keyword: R,
        cond: Node,
        then_t: Option<R>,
        if_true: Option<Node>,
        else_t: Option<R>,
        if_false: Option<Node>,
        end: Option<R>,
    ) -> Node {
        let end_l = end
            .or_else(|| expr_opt(if_false.as_ref()))
            .or(else_t)
            .or_else(|| expr_opt(if_true.as_ref()))
            .or(then_t)
            .or_else(|| expr(&cond));
        let range = join_opt(Some(keyword), end_l);
        self.n(
            Kind::If,
            vec![
                Child::Node(check_condition(cond, self)),
                opt(if_true),
                opt(if_false),
            ],
            range,
        )
    }

    /// ref: default.rb#condition_mod
    fn condition_mod(&self, if_true: Option<Node>, if_false: Option<Node>, cond: Node) -> Node {
        let pre = expr_opt(if_true.as_ref().or(if_false.as_ref()));
        let range = join_opt(pre, expr(&cond));
        self.n(
            Kind::If,
            vec![
                Child::Node(check_condition(cond, self)),
                opt(if_true),
                opt(if_false),
            ],
            range,
        )
    }

    /// ref: default.rb#rescue_body, #rescue_body_map
    fn rescue_body(
        &self,
        keyword: R,
        exc_list: Option<Node>,
        exc_var: Option<Node>,
        then_t: Option<R>,
        body: Option<Node>,
    ) -> Node {
        let end_l = expr_opt(body.as_ref())
            .or(then_t)
            .or_else(|| expr_opt(exc_var.as_ref()))
            .or_else(|| expr_opt(exc_list.as_ref()))
            .unwrap_or(keyword);
        self.n(
            Kind::Resbody,
            vec![opt(exc_list), opt(exc_var), opt(body)],
            Some(join(keyword, end_l)),
        )
    }

    /// ref: default.rb#begin_body. The flag says whether the result is a
    /// `begin` without delimiters, which `begin` and `begin_keyword` splice.
    fn begin_body(
        &self,
        compound: (Option<Node>, bool),
        rescue_bodies: Vec<Node>,
        else_t: Option<R>,
        else_: Option<Node>,
        ensure_t: Option<R>,
        ensure_: Option<Node>,
    ) -> (Option<Node>, bool) {
        let (mut stmt, mut bare) = compound;
        if !rescue_bodies.is_empty() {
            let begin_l = expr_opt(stmt.as_ref()).or_else(|| expr_opt(rescue_bodies.first()));
            let end_l = if else_t.is_some() {
                expr_opt(else_.as_ref()).or(else_t)
            } else {
                expr_opt(rescue_bodies.last())
            };
            let mut children = vec![opt(stmt)];
            children.extend(nodes(rescue_bodies));
            children.push(opt(else_));
            stmt = Some(self.n(Kind::Rescue, children, join_opt(begin_l, end_l)));
            bare = false;
        } else if let Some(else_r) = else_t {
            let mut statements: Vec<Child> = match stmt {
                Some(s) if s.is(Kind::Begin) => s.children,
                Some(s) => vec![Child::Node(s)],
                None => vec![],
            };
            let else_range = Self::collection(Some(else_r), expr_opt(else_.as_ref()), None);
            statements.push(Child::Node(self.n(
                Kind::Begin,
                vec![opt(else_)],
                else_range,
            )));
            let range = span_children(&statements);
            stmt = Some(self.n(Kind::Begin, statements, range));
            bare = true;
        }
        if let Some(ensure_r) = ensure_t {
            let begin_l = expr_opt(stmt.as_ref()).or(Some(ensure_r));
            let end_l = expr_opt(ensure_.as_ref()).or(Some(ensure_r));
            stmt = Some(self.n(
                Kind::Ensure,
                vec![opt(stmt), opt(ensure_)],
                join_opt(begin_l, end_l),
            ));
            bare = false;
        }
        (stmt, bare)
    }

    /// ref: default.rb#begin
    fn begin(&self, begin: R, body: (Option<Node>, bool), end: R) -> Node {
        let range = Some(join(begin, end));
        match body {
            (None, _) => self.n(Kind::Begin, vec![], range),
            (Some(b), true) if b.is(Kind::Begin) => self.n(Kind::Begin, b.children, range),
            (Some(b), _) => self.n(Kind::Begin, vec![Child::Node(b)], range),
        }
    }

    /// ref: default.rb#begin_keyword
    fn begin_keyword(&self, begin: R, body: (Option<Node>, bool), end: Option<R>) -> Node {
        let range = Self::collection(Some(begin), None, end);
        match body {
            (None, _) => self.n(Kind::Kwbegin, vec![], range),
            (Some(b), true) if b.is(Kind::Begin) => self.n(Kind::Kwbegin, b.children, range),
            (Some(b), _) => self.n(Kind::Kwbegin, vec![Child::Node(b)], range),
        }
    }

    /// ref: default.rb#args (with `emit_forward_arg = false`)
    fn args(&self, begin: Option<R>, args: Vec<Node>, end: Option<R>) -> Node {
        let range = Self::collection(begin, span(&args), end);
        if args.len() == 1 && args[0].is(Kind::ForwardArg) {
            self.n(Kind::ForwardArgs, vec![], range)
        } else {
            self.n(Kind::Args, nodes(args), range)
        }
    }

    /// ref: default.rb#block. `args` is an `args` node or, for numbered
    /// parameters, their count.
    fn block(&self, call: Node, args: BlockArgs, body: Option<Node>, end: R) -> Node {
        let (kind, args) = match args {
            BlockArgs::Args(a) => (Kind::Block, Child::Node(a)),
            BlockArgs::Numbered(max) => (Kind::Numblock, Child::Lit(max.to_string())),
        };
        let wraps = matches!(
            call.kind,
            Kind::Send | Kind::Csend | Kind::Index | Kind::Super | Kind::Zsuper | Kind::Lambda
        );
        if wraps || call.children.is_empty() {
            let range = join_opt(expr(&call), Some(end));
            return self.n(kind, vec![Child::Node(call), args, opt(body)], range);
        }
        // `return foo 1 do end`: the block goes on the keyword's argument.
        let outer_kind = call.kind;
        let outer_loc = expr(&call);
        let mut children = call.children;
        let Child::Node(actual) = children.remove(0) else {
            return self.n(kind, vec![Child::Nil, args, opt(body)], Some(end));
        };
        let range = join_opt(expr(&actual), Some(end));
        let block = self.n(kind, vec![Child::Node(actual), args, opt(body)], range);
        let outer_range = join_opt(outer_loc, expr(&block));
        self.n(outer_kind, vec![Child::Node(block)], outer_range)
    }

    /// ref: default.rb#loop, #loop_mod
    fn while_loop(
        &self,
        kind: Kind,
        keyword: R,
        cond: Node,
        body: Option<Node>,
        end: Option<R>,
    ) -> Node {
        let range = join(keyword, end.unwrap_or(keyword));
        self.n(
            kind,
            vec![Child::Node(check_condition(cond, self)), opt(body)],
            Some(range),
        )
    }

    fn while_mod(&self, kind: Kind, body: Option<Node>, cond: Node) -> Node {
        let kind = match (kind, body.as_ref()) {
            (Kind::While, Some(b)) if b.is(Kind::Kwbegin) => Kind::WhilePost,
            (Kind::Until, Some(b)) if b.is(Kind::Kwbegin) => Kind::UntilPost,
            (k, _) => k,
        };
        let range = join_opt(expr_opt(body.as_ref()), expr(&cond));
        self.n(
            kind,
            vec![Child::Node(check_condition(cond, self)), opt(body)],
            range,
        )
    }

    /// ref: default.rb#match_var
    fn match_var(&self, name: String, range: R) -> Node {
        self.n(Kind::MatchVar, vec![Child::Sym(name)], Some(range))
    }

    /// ref: default.rb#match_rest
    fn match_rest(&self, star: R, name: Option<R>) -> Node {
        match name {
            None => self.n(Kind::MatchRest, vec![], Some(star)),
            Some(nr) => {
                let var = self.match_var(self.slice(nr), nr);
                self.n(
                    Kind::MatchRest,
                    vec![Child::Node(var)],
                    Some(join(star, nr)),
                )
            }
        }
    }

    /// ref: default.rb#const_pattern
    fn const_pattern(&self, constant: Node, pattern: Node, rdelim: Option<R>) -> Node {
        let range = join_opt(expr(&constant), rdelim);
        self.n(
            Kind::ConstPattern,
            vec![Child::Node(constant), Child::Node(pattern)],
            range,
        )
    }

    /// ref: default.rb#array_pattern
    fn array_pattern(&self, lbrack: Option<R>, elements: Vec<Node>, rbrack: Option<R>) -> Node {
        let range = Self::collection(lbrack, span(&elements), rbrack);
        let mut trailing_comma = false;
        let children = elements
            .into_iter()
            .map(|e| {
                trailing_comma = e.is(Kind::MatchWithTrailingComma);
                if trailing_comma {
                    e.children.into_iter().next().unwrap_or(Child::Nil)
                } else {
                    Child::Node(e)
                }
            })
            .collect();
        let kind = if trailing_comma {
            Kind::ArrayPatternWithTail
        } else {
            Kind::ArrayPattern
        };
        self.n(kind, children, range)
    }

    // ----- the translator --------------------------------------------------

    /// A list of statements. ref: compiler.rb#visit_statements_node,
    /// default.rb#compstmt
    fn statements(&mut self, node: Option<pm::StatementsNode<'_>>) -> Option<Node> {
        self.statements_bare(node).0
    }

    fn statements_bare(&mut self, node: Option<pm::StatementsNode<'_>>) -> (Option<Node>, bool) {
        let Some(node) = node else {
            return (None, false);
        };
        let mut list = self.visit_all(&node.body());
        match list.len() {
            0 => (None, false),
            1 => (list.pop(), false),
            _ => {
                let range = span(&list);
                (Some(self.n(Kind::Begin, nodes(list), range)), true)
            }
        }
    }

    /// The body of a `(…)`, `#{…}`, `def`, `class` or block: statements, or
    /// a `BeginNode` without `begin` when there is a `rescue` or `ensure`.
    fn body_bare(&mut self, node: Option<pm::Node<'_>>) -> (Option<Node>, bool) {
        let Some(node) = node else {
            return (None, false);
        };
        if let Some(s) = node.as_statements_node() {
            return self.statements_bare(Some(s));
        }
        if let Some(b) = node.as_begin_node() {
            return self.begin_node(&b);
        }
        (self.visit(&node), false)
    }

    fn body(&mut self, node: Option<pm::Node<'_>>) -> Option<Node> {
        self.body_bare(node).0
    }

    #[allow(clippy::cognitive_complexity)]
    fn visit(&mut self, node: &pm::Node<'_>) -> Option<Node> {
        use pm::Node as P;
        let loc = node_r(node);
        match node {
            P::AliasMethodNode { .. } => node
                .as_alias_method_node()
                .map(|n| self.alias(r(&n.keyword_loc()), &n.new_name(), &n.old_name())),
            P::AliasGlobalVariableNode { .. } => node
                .as_alias_global_variable_node()
                .map(|n| self.alias(r(&n.keyword_loc()), &n.new_name(), &n.old_name())),
            P::AlternationPatternNode { .. } => node.as_alternation_pattern_node().and_then(|n| {
                let left = self.visit(&n.left())?;
                let right = self.visit(&n.right())?;
                Some(self.binary(Kind::MatchAlt, left, right))
            }),
            P::AndNode { .. } => node.as_and_node().and_then(|n| {
                let left = self.visit(&n.left())?;
                let right = self.visit(&n.right())?;
                Some(self.binary(Kind::And, left, right))
            }),
            P::OrNode { .. } => node.as_or_node().and_then(|n| {
                let left = self.visit(&n.left())?;
                let right = self.visit(&n.right())?;
                Some(self.binary(Kind::Or, left, right))
            }),
            P::ArrayNode { .. } => node.as_array_node().map(|n| self.array_node(&n)),
            P::ArrayPatternNode { .. } => node
                .as_array_pattern_node()
                .map(|n| self.array_pattern_node(&n)),
            P::AssocNode { .. } => node.as_assoc_node().and_then(|n| self.assoc(&n)),
            P::AssocSplatNode { .. } => node.as_assoc_splat_node().map(|n| {
                let op = r(&n.operator_loc());
                if self.in_pattern {
                    self.match_rest(op, n.value().map(|v| node_r(&v)))
                } else if n.value().is_none() && self.forwarding.kwrest {
                    self.n(Kind::ForwardedKwrestarg, vec![], Some(op))
                } else {
                    let value = self.visit_opt(n.value());
                    self.unary(Kind::Kwsplat, op, value)
                }
            }),
            P::BackReferenceReadNode { .. } => Some(self.token_sym(Kind::BackRef, loc)),
            P::BeginNode { .. } => node.as_begin_node().and_then(|n| self.begin_node(&n).0),
            P::BlockArgumentNode { .. } => node.as_block_argument_node().map(|n| {
                let value = self.visit_opt(n.expression());
                self.unary(Kind::BlockPass, r(&n.operator_loc()), value)
            }),
            P::BlockLocalVariableNode { .. } => Some(self.token_sym(Kind::Shadowarg, loc)),
            P::BlockParameterNode { .. } => node.as_block_parameter_node().map(|n| {
                let name_r = n.name_loc().map(|l| r(&l));
                let name = name_r.map_or(Child::Nil, |nr| Child::Sym(self.slice(nr)));
                let range = join_opt(Some(r(&n.operator_loc())), name_r);
                self.n(Kind::Blockarg, vec![name], range)
            }),
            P::BreakNode { .. } => node.as_break_node().map(|n| {
                let args = self.arguments(n.arguments());
                self.keyword_cmd(Kind::Break, r(&n.keyword_loc()), None, args)
            }),
            P::NextNode { .. } => node.as_next_node().map(|n| {
                let args = self.arguments(n.arguments());
                self.keyword_cmd(Kind::Next, r(&n.keyword_loc()), None, args)
            }),
            P::ReturnNode { .. } => node.as_return_node().map(|n| {
                let args = self.arguments(n.arguments());
                self.keyword_cmd(Kind::Return, r(&n.keyword_loc()), None, args)
            }),
            P::CallNode { .. } => node.as_call_node().map(|n| self.call(&n)),
            P::CallOperatorWriteNode { .. } => node.as_call_operator_write_node().map(|n| {
                let lhs = self.call_lhs(
                    n.receiver(),
                    n.call_operator_loc(),
                    n.message_loc(),
                    &name_of(&n.read_name()),
                );
                let value = self.visit(&n.value());
                let op = self.bytes(r(&n.binary_operator_loc()));
                self.op_assign(lhs, op.strip_suffix(b"=").unwrap_or(op), value)
            }),
            P::CallAndWriteNode { .. } => node.as_call_and_write_node().map(|n| {
                let lhs = self.call_lhs(
                    n.receiver(),
                    n.call_operator_loc(),
                    n.message_loc(),
                    &name_of(&n.read_name()),
                );
                let value = self.visit(&n.value());
                self.op_assign(lhs, b"&&", value)
            }),
            P::CallOrWriteNode { .. } => node.as_call_or_write_node().map(|n| {
                let lhs = self.call_lhs(
                    n.receiver(),
                    n.call_operator_loc(),
                    n.message_loc(),
                    &name_of(&n.read_name()),
                );
                let value = self.visit(&n.value());
                self.op_assign(lhs, b"||", value)
            }),
            P::CallTargetNode { .. } => node.as_call_target_node().map(|n| {
                let receiver = self.visit(&n.receiver());
                let csend = self.bytes(r(&n.call_operator_loc())) == b"&.";
                self.attr_asgn(receiver, csend, r(&n.message_loc()))
            }),
            P::CapturePatternNode { .. } => node.as_capture_pattern_node().and_then(|n| {
                let value = self.visit(&n.value())?;
                let target = self.visit(&n.target().as_node())?;
                Some(self.binary(Kind::MatchAs, value, target))
            }),
            P::CaseNode { .. } => node.as_case_node().map(|n| {
                let pred = self.visit_opt(n.predicate());
                let mut children = vec![opt(pred)];
                children.extend(nodes(self.visit_all(&n.conditions())));
                let else_ = n
                    .else_clause()
                    .and_then(|e| self.statements(e.statements()));
                children.push(opt(else_));
                let range = join(r(&n.case_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(Kind::Case, children, Some(range))
            }),
            P::CaseMatchNode { .. } => node.as_case_match_node().map(|n| {
                let pred = self.visit_opt(n.predicate());
                let mut children = vec![opt(pred)];
                children.extend(nodes(self.visit_all(&n.conditions())));
                let else_ = match n.else_clause() {
                    Some(e) => match self.statements(e.statements()) {
                        Some(body) => Some(body),
                        None => {
                            Some(self.n(Kind::EmptyElse, vec![], Some(r(&e.else_keyword_loc()))))
                        }
                    },
                    None => None,
                };
                children.push(opt(else_));
                let range = join(r(&n.case_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(Kind::CaseMatch, children, Some(range))
            }),
            P::ClassNode { .. } => node.as_class_node().map(|n| {
                let name = self.visit(&n.constant_path());
                let superclass = self.visit_opt(n.superclass());
                let body = self.with(Some(Forwarding::default()), None, None, |s| {
                    s.body(n.body())
                });
                let range = join(r(&n.class_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(
                    Kind::Class,
                    vec![opt(name), opt(superclass), opt(body)],
                    Some(range),
                )
            }),
            P::ModuleNode { .. } => node.as_module_node().map(|n| {
                let name = self.visit(&n.constant_path());
                let body = self.with(Some(Forwarding::default()), None, None, |s| {
                    s.body(n.body())
                });
                let range = join(r(&n.module_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(Kind::Module, vec![opt(name), opt(body)], Some(range))
            }),
            P::SingletonClassNode { .. } => node.as_singleton_class_node().map(|n| {
                let expression = self.visit(&n.expression());
                let body = self.with(Some(Forwarding::default()), None, None, |s| {
                    s.body(n.body())
                });
                let range = join(r(&n.class_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(Kind::Sclass, vec![opt(expression), opt(body)], Some(range))
            }),
            P::ClassVariableReadNode { .. } => Some(self.token_sym(Kind::Cvar, loc)),
            P::ClassVariableTargetNode { .. } => Some(self.token_sym(Kind::Cvasgn, loc)),
            P::ClassVariableWriteNode { .. } => node.as_class_variable_write_node().map(|n| {
                let lhs = self.token_sym(Kind::Cvasgn, r(&n.name_loc()));
                let value = self.visit(&n.value());
                self.assign(lhs, value)
            }),
            P::ClassVariableOperatorWriteNode { .. } => {
                node.as_class_variable_operator_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Cvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::ClassVariableAndWriteNode { .. } => {
                node.as_class_variable_and_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Cvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::ClassVariableOrWriteNode { .. } => node.as_class_variable_or_write_node().map(|n| {
                let lhs = self.token_sym(Kind::Cvasgn, r(&n.name_loc()));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::InstanceVariableReadNode { .. } => Some(self.token_sym(Kind::Ivar, loc)),
            P::InstanceVariableTargetNode { .. } => Some(self.token_sym(Kind::Ivasgn, loc)),
            P::InstanceVariableWriteNode { .. } => {
                node.as_instance_variable_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Ivasgn, r(&n.name_loc()));
                    let value = self.visit(&n.value());
                    self.assign(lhs, value)
                })
            }
            P::InstanceVariableOperatorWriteNode { .. } => {
                node.as_instance_variable_operator_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Ivasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::InstanceVariableAndWriteNode { .. } => {
                node.as_instance_variable_and_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Ivasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::InstanceVariableOrWriteNode { .. } => {
                node.as_instance_variable_or_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Ivasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::GlobalVariableReadNode { .. } => Some(self.token_sym(Kind::Gvar, loc)),
            P::GlobalVariableTargetNode { .. } => Some(self.token_sym(Kind::Gvasgn, loc)),
            P::GlobalVariableWriteNode { .. } => node.as_global_variable_write_node().map(|n| {
                let lhs = self.token_sym(Kind::Gvasgn, r(&n.name_loc()));
                let value = self.visit(&n.value());
                self.assign(lhs, value)
            }),
            P::GlobalVariableOperatorWriteNode { .. } => {
                node.as_global_variable_operator_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Gvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::GlobalVariableAndWriteNode { .. } => {
                node.as_global_variable_and_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Gvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::GlobalVariableOrWriteNode { .. } => {
                node.as_global_variable_or_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Gvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::LocalVariableReadNode { .. } => node
                .as_local_variable_read_node()
                .map(|n| self.n(Kind::Lvar, vec![Child::Sym(name_of(&n.name()))], Some(loc))),
            P::ItLocalVariableReadNode { .. } => {
                // Departure: parser 3.3 does not know `it` and calls a method.
                Some(self.n(Kind::Lvar, vec![Child::Sym("it".into())], Some(loc)))
            }
            P::LocalVariableTargetNode { .. } => node.as_local_variable_target_node().map(|n| {
                if self.in_pattern {
                    self.match_var(name_of(&n.name()), loc)
                } else {
                    self.token_sym(Kind::Lvasgn, loc)
                }
            }),
            P::LocalVariableWriteNode { .. } => node.as_local_variable_write_node().map(|n| {
                let lhs = self.token_sym(Kind::Lvasgn, r(&n.name_loc()));
                let value = self.visit(&n.value());
                self.assign(lhs, value)
            }),
            P::LocalVariableOperatorWriteNode { .. } => {
                node.as_local_variable_operator_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Lvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::LocalVariableAndWriteNode { .. } => {
                node.as_local_variable_and_write_node().map(|n| {
                    let lhs = self.token_sym(Kind::Lvasgn, r(&n.name_loc()));
                    self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
                })
            }
            P::LocalVariableOrWriteNode { .. } => node.as_local_variable_or_write_node().map(|n| {
                let lhs = self.token_sym(Kind::Lvasgn, r(&n.name_loc()));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::ConstantReadNode { .. } => node
                .as_constant_read_node()
                .map(|n| self.constant(None, name_of(&n.name()), loc, loc)),
            P::ConstantTargetNode { .. } => node
                .as_constant_target_node()
                .map(|n| Self::assignable(self.constant(None, name_of(&n.name()), loc, loc))),
            P::ConstantWriteNode { .. } => node.as_constant_write_node().map(|n| {
                let nr = r(&n.name_loc());
                let lhs = Self::assignable(self.constant(None, name_of(&n.name()), nr, nr));
                let value = self.visit(&n.value());
                self.assign(lhs, value)
            }),
            P::ConstantOperatorWriteNode { .. } => {
                node.as_constant_operator_write_node().map(|n| {
                    let nr = r(&n.name_loc());
                    let lhs = Self::assignable(self.constant(None, name_of(&n.name()), nr, nr));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::ConstantAndWriteNode { .. } => node.as_constant_and_write_node().map(|n| {
                let nr = r(&n.name_loc());
                let lhs = Self::assignable(self.constant(None, name_of(&n.name()), nr, nr));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::ConstantOrWriteNode { .. } => node.as_constant_or_write_node().map(|n| {
                let nr = r(&n.name_loc());
                let lhs = Self::assignable(self.constant(None, name_of(&n.name()), nr, nr));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::ConstantPathNode { .. } => node.as_constant_path_node().map(|n| {
                self.constant_path(
                    n.parent(),
                    n.name(),
                    r(&n.delimiter_loc()),
                    r(&n.name_loc()),
                )
            }),
            P::ConstantPathTargetNode { .. } => node.as_constant_path_target_node().map(|n| {
                Self::assignable(self.constant_path(
                    n.parent(),
                    n.name(),
                    r(&n.delimiter_loc()),
                    r(&n.name_loc()),
                ))
            }),
            P::ConstantPathWriteNode { .. } => node.as_constant_path_write_node().map(|n| {
                let lhs = Self::assignable(self.constant_path_node(&n.target()));
                let value = self.visit(&n.value());
                self.assign(lhs, value)
            }),
            P::ConstantPathOperatorWriteNode { .. } => {
                node.as_constant_path_operator_write_node().map(|n| {
                    let lhs = Self::assignable(self.constant_path_node(&n.target()));
                    self.var_op_assign(lhs, r(&n.binary_operator_loc()), &n.value())
                })
            }
            P::ConstantPathAndWriteNode { .. } => node.as_constant_path_and_write_node().map(|n| {
                let lhs = Self::assignable(self.constant_path_node(&n.target()));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::ConstantPathOrWriteNode { .. } => node.as_constant_path_or_write_node().map(|n| {
                let lhs = Self::assignable(self.constant_path_node(&n.target()));
                self.var_op_assign(lhs, r(&n.operator_loc()), &n.value())
            }),
            P::DefNode { .. } => node.as_def_node().map(|n| self.def(&n)),
            P::DefinedNode { .. } => node.as_defined_node().map(|n| self.defined(&n)),
            P::ElseNode { .. } => node
                .as_else_node()
                .and_then(|n| self.statements(n.statements())),
            P::EmbeddedStatementsNode { .. } => node.as_embedded_statements_node().map(|n| {
                let body = self.statements_bare(n.statements());
                self.begin(r(&n.opening_loc()), body, r(&n.closing_loc()))
            }),
            P::EmbeddedVariableNode { .. } => node.as_embedded_variable_node().and_then(|n| {
                // The gem's lexer reads `"#$&"` as a global variable.
                let variable = n.variable();
                if variable.as_back_reference_read_node().is_some() {
                    return Some(self.token_sym(Kind::Gvar, node_r(&variable)));
                }
                self.visit(&variable)
            }),
            P::FalseNode { .. } => Some(self.n(Kind::False, vec![], Some(loc))),
            P::TrueNode { .. } => Some(self.n(Kind::True, vec![], Some(loc))),
            P::NilNode { .. } => Some(self.n(Kind::Nil, vec![], Some(loc))),
            P::SelfNode { .. } => Some(self.n(Kind::SelfRef, vec![], Some(loc))),
            P::RedoNode { .. } => Some(self.n(Kind::Redo, vec![], Some(loc))),
            P::RetryNode { .. } => Some(self.n(Kind::Retry, vec![], Some(loc))),
            P::FindPatternNode { .. } => node.as_find_pattern_node().map(|n| {
                let mut elements = vec![];
                elements.extend(self.visit(&n.left().as_node()));
                elements.extend(self.visit_all(&n.requireds()));
                elements.extend(self.visit(&n.right().as_node()));
                let opening = n.opening_loc().map(|l| r(&l));
                let closing = n.closing_loc().map(|l| r(&l));
                match n.constant().and_then(|c| self.visit(&c)) {
                    Some(constant) => {
                        let range = span(&elements);
                        let pattern = self.n(Kind::FindPattern, nodes(elements), range);
                        self.const_pattern(constant, pattern, closing)
                    }
                    None => {
                        let range = Self::collection(opening, span(&elements), closing);
                        self.n(Kind::FindPattern, nodes(elements), range)
                    }
                }
            }),
            P::FloatNode { .. } => node.as_float_node().map(|n| {
                let negative = self.bytes(loc).starts_with(b"-");
                let value = if negative {
                    -n.value().abs()
                } else {
                    n.value().abs()
                };
                self.n(Kind::Float, vec![Child::Lit(ruby_float(value))], Some(loc))
            }),
            P::IntegerNode { .. } => node.as_integer_node().map(|n| {
                let sign = if self.bytes(loc).starts_with(b"-") {
                    "-"
                } else {
                    ""
                };
                let text = format!("{sign}{}", integer_text(&n.value()));
                self.n(Kind::Int, vec![Child::Lit(text)], Some(loc))
            }),
            P::RationalNode { .. } => node.as_rational_node().map(|n| {
                let sign = if self.bytes(loc).starts_with(b"-") {
                    "-"
                } else {
                    ""
                };
                let text = format!(
                    "({sign}{}/{})",
                    integer_text(&n.numerator()),
                    integer_text(&n.denominator())
                );
                self.n(Kind::Rational, vec![Child::Lit(text)], Some(loc))
            }),
            P::ImaginaryNode { .. } => node.as_imaginary_node().map(|n| {
                let negative = self.bytes(loc).starts_with(b"-");
                let numeric = n.numeric();
                let magnitude = if let Some(i) = numeric.as_integer_node() {
                    integer_text(&i.value())
                } else if let Some(f) = numeric.as_float_node() {
                    ruby_float(f.value().abs())
                } else if let Some(q) = numeric.as_rational_node() {
                    format!(
                        "({}/{})",
                        integer_text(&q.numerator()),
                        integer_text(&q.denominator())
                    )
                } else {
                    "0".into()
                };
                let star = if magnitude.ends_with(|c: char| c.is_ascii_digit()) {
                    ""
                } else {
                    "*"
                };
                let sign = if negative { '-' } else { '+' };
                let text = format!("(0{sign}{magnitude}{star}i)");
                self.n(Kind::Complex, vec![Child::Lit(text)], Some(loc))
            }),
            P::FlipFlopNode { .. } => node.as_flip_flop_node().map(|n| {
                let left = self.visit_opt(n.left());
                let right = self.visit_opt(n.right());
                let kind = if n.is_exclude_end() {
                    Kind::Erange
                } else {
                    Kind::Irange
                };
                self.range(kind, left, r(&n.operator_loc()), right)
            }),
            P::RangeNode { .. } => node.as_range_node().map(|n| {
                let left = self.visit_opt(n.left());
                let right = self.visit_opt(n.right());
                let kind = if n.is_exclude_end() {
                    Kind::Erange
                } else {
                    Kind::Irange
                };
                self.range(kind, left, r(&n.operator_loc()), right)
            }),
            P::ForNode { .. } => node.as_for_node().map(|n| {
                let index = self.visit(&n.index());
                let collection = self.visit(&n.collection());
                let body = self.statements(n.statements());
                let range = join(r(&n.for_keyword_loc()), r(&n.end_keyword_loc()));
                self.n(
                    Kind::For,
                    vec![opt(index), opt(collection), opt(body)],
                    Some(range),
                )
            }),
            P::ForwardingArgumentsNode { .. } => {
                Some(self.n(Kind::ForwardedArgs, vec![], Some(loc)))
            }
            P::ForwardingParameterNode { .. } => Some(self.n(Kind::ForwardArg, vec![], Some(loc))),
            P::ForwardingSuperNode { .. } => node.as_forwarding_super_node().map(|n| {
                let call = self.n(Kind::Zsuper, vec![], Some((loc.0, loc.0 + 5)));
                match n.block() {
                    Some(b) => self.visit_block(call, &b),
                    None => call,
                }
            }),
            P::HashNode { .. } => node.as_hash_node().map(|n| {
                let pairs = self.visit_all(&n.elements());
                self.associate(Some(r(&n.opening_loc())), pairs, Some(r(&n.closing_loc())))
            }),
            P::KeywordHashNode { .. } => node.as_keyword_hash_node().map(|n| {
                let pairs = self.visit_all(&n.elements());
                self.associate(None, pairs, None)
            }),
            P::HashPatternNode { .. } => node.as_hash_pattern_node().map(|n| {
                let mut elements = self.visit_all(&n.elements());
                elements.extend(self.visit_opt(n.rest()));
                let opening = n.opening_loc().map(|l| r(&l));
                let closing = n.closing_loc().map(|l| r(&l));
                match n.constant().and_then(|c| self.visit(&c)) {
                    Some(constant) => {
                        let range = span(&elements);
                        let pattern = self.n(Kind::HashPattern, nodes(elements), range);
                        self.const_pattern(constant, pattern, closing)
                    }
                    None => {
                        let range = Self::collection(opening, span(&elements), closing);
                        self.n(Kind::HashPattern, nodes(elements), range)
                    }
                }
            }),
            P::IfNode { .. } => node.as_if_node().and_then(|n| self.if_node(&n)),
            P::UnlessNode { .. } => node.as_unless_node().and_then(|n| self.unless_node(&n)),
            P::InNode { .. } => node.as_in_node().map(|n| self.in_node(&n)),
            P::IndexOperatorWriteNode { .. } => node.as_index_operator_write_node().map(|n| {
                let lhs = self.index_lhs(
                    n.receiver(),
                    n.arguments(),
                    n.block(),
                    r(&n.closing_loc()),
                    "[]",
                );
                let value = self.visit(&n.value());
                let op = self.bytes(r(&n.binary_operator_loc()));
                self.op_assign(lhs, op.strip_suffix(b"=").unwrap_or(op), value)
            }),
            P::IndexAndWriteNode { .. } => node.as_index_and_write_node().map(|n| {
                let lhs = self.index_lhs(
                    n.receiver(),
                    n.arguments(),
                    n.block(),
                    r(&n.closing_loc()),
                    "[]",
                );
                let value = self.visit(&n.value());
                self.op_assign(lhs, b"&&", value)
            }),
            P::IndexOrWriteNode { .. } => node.as_index_or_write_node().map(|n| {
                let lhs = self.index_lhs(
                    n.receiver(),
                    n.arguments(),
                    n.block(),
                    r(&n.closing_loc()),
                    "[]",
                );
                let value = self.visit(&n.value());
                self.op_assign(lhs, b"||", value)
            }),
            P::IndexTargetNode { .. } => node.as_index_target_node().map(|n| {
                self.index_lhs(
                    Some(n.receiver()),
                    n.arguments(),
                    None,
                    r(&n.closing_loc()),
                    "[]=",
                )
            }),
            P::InterpolatedMatchLastLineNode { .. } => {
                node.as_interpolated_match_last_line_node().map(|n| {
                    let opening = r(&n.opening_loc());
                    let closing = r(&n.closing_loc());
                    let delimiters = self.regexp_delimiters(opening, closing);
                    let parts = self.interpolation_with(
                        &n.parts(),
                        Some(self.bytes(opening)),
                        Some(delimiters),
                    );
                    self.regexp_compose(opening, parts, closing)
                })
            }
            P::InterpolatedRegularExpressionNode { .. } => {
                node.as_interpolated_regular_expression_node().map(|n| {
                    let opening = r(&n.opening_loc());
                    let closing = r(&n.closing_loc());
                    let delimiters = self.regexp_delimiters(opening, closing);
                    let parts = self.interpolation_with(
                        &n.parts(),
                        Some(self.bytes(opening)),
                        Some(delimiters),
                    );
                    self.regexp_compose(opening, parts, closing)
                })
            }
            P::InterpolatedStringNode { .. } => node
                .as_interpolated_string_node()
                .map(|n| self.interpolated_string(&n)),
            P::InterpolatedSymbolNode { .. } => node.as_interpolated_symbol_node().map(|n| {
                let opening = n.opening_loc().map(|l| r(&l));
                let parts = self.interpolation(&n.parts(), opening.map(|o| self.bytes(o)));
                self.symbol_compose(opening, parts, n.closing_loc().map(|l| r(&l)))
            }),
            P::InterpolatedXStringNode { .. } => node.as_interpolated_x_string_node().map(|n| {
                let opening = r(&n.opening_loc());
                if self.bytes(opening).starts_with(b"<<") {
                    let parts: Vec<HeredocPart<'_>> =
                        n.parts().iter().map(HeredocPart::Prism).collect();
                    return self.heredoc(opening, &parts, true);
                }
                let parts = self.interpolation(&n.parts(), Some(self.bytes(opening)));
                self.xstring_compose(Some(opening), parts, Some(r(&n.closing_loc())))
            }),
            P::KeywordRestParameterNode { .. } => node.as_keyword_rest_parameter_node().map(|n| {
                let op = r(&n.operator_loc());
                match n.name_loc().map(|l| r(&l)) {
                    Some(nr) => self.n(
                        Kind::Kwrestarg,
                        vec![Child::Sym(self.slice(nr))],
                        Some(join(op, nr)),
                    ),
                    None => self.n(Kind::Kwrestarg, vec![], Some(op)),
                }
            }),
            P::LambdaNode { .. } => node.as_lambda_node().map(|n| self.lambda(&n)),
            P::MatchPredicateNode { .. } => node.as_match_predicate_node().and_then(|n| {
                let value = self.visit(&n.value())?;
                let pattern = self.with(None, None, Some(true), |s| s.visit(&n.pattern()))?;
                Some(self.binary(Kind::MatchPatternP, value, pattern))
            }),
            P::MatchRequiredNode { .. } => node.as_match_required_node().and_then(|n| {
                let value = self.visit(&n.value())?;
                let pattern = self.with(None, None, Some(true), |s| s.visit(&n.pattern()))?;
                Some(self.binary(Kind::MatchPattern, value, pattern))
            }),
            P::MatchWriteNode { .. } => node.as_match_write_node().and_then(|n| {
                let call = n.call();
                let receiver = self.visit_opt(call.receiver())?;
                let arg = call
                    .arguments()
                    .and_then(|a| a.arguments().first())
                    .and_then(|a| self.visit(&a));
                Some(self.match_op(receiver, arg))
            }),
            P::MultiTargetNode { .. } => node.as_multi_target_node().map(|n| {
                let mut elements = multi_target_elements(&n.lefts(), n.rest(), &n.rights());
                if !self.in_destructure {
                    elements = collapse_nested_targets(elements, n.rest().is_none());
                }
                let items = self.visit_vec(&elements);
                let range = Self::collection(
                    n.lparen_loc().map(|l| r(&l)),
                    span(&items),
                    n.rparen_loc().map(|l| r(&l)),
                );
                self.n(Kind::Mlhs, nodes(items), range)
            }),
            P::MultiWriteNode { .. } => node.as_multi_write_node().map(|n| {
                let elements = multi_target_elements(&n.lefts(), n.rest(), &n.rights());
                let elements = collapse_nested_targets(elements, n.rest().is_none());
                let items = self.visit_vec(&elements);
                let range = Self::collection(
                    n.lparen_loc().map(|l| r(&l)),
                    span(&items),
                    n.rparen_loc().map(|l| r(&l)),
                );
                let mlhs = self.n(Kind::Mlhs, nodes(items), range);
                let value = self.visit(&n.value());
                let range = join_opt(expr(&mlhs), expr_opt(value.as_ref()));
                self.n(Kind::Masgn, vec![Child::Node(mlhs), opt(value)], range)
            }),
            P::NoBlockParameterNode { .. } => Some(self.n(Kind::Blocknilarg, vec![], Some(loc))),
            P::NoKeywordsParameterNode { .. } => {
                let kind = if self.in_pattern {
                    Kind::MatchNilPattern
                } else {
                    Kind::Kwnilarg
                };
                Some(self.n(kind, vec![], Some(loc)))
            }
            // A block reads these itself (`BlockArgs`).
            P::ItParametersNode { .. } | P::NumberedParametersNode { .. } => {
                Some(self.args(None, vec![], None))
            }
            P::NumberedReferenceReadNode { .. } => {
                node.as_numbered_reference_read_node().map(|n| {
                    self.n(
                        Kind::NthRef,
                        vec![Child::Lit(n.number().to_string())],
                        Some(loc),
                    )
                })
            }
            P::OptionalKeywordParameterNode { .. } => {
                node.as_optional_keyword_parameter_node().map(|n| {
                    let nr = r(&n.name_loc());
                    let value = self.visit(&n.value());
                    let range = join_opt(Some(nr), expr_opt(value.as_ref()));
                    self.n(
                        Kind::Kwoptarg,
                        vec![Child::Sym(name_of(&n.name())), opt(value)],
                        range,
                    )
                })
            }
            P::OptionalParameterNode { .. } => node.as_optional_parameter_node().map(|n| {
                let nr = r(&n.name_loc());
                let value = self.visit(&n.value());
                let range = join_opt(Some(nr), expr_opt(value.as_ref()));
                self.n(
                    Kind::Optarg,
                    vec![Child::Sym(self.slice(nr)), opt(value)],
                    range,
                )
            }),
            P::RequiredKeywordParameterNode { .. } => {
                node.as_required_keyword_parameter_node().map(|n| {
                    let nr = r(&n.name_loc());
                    self.n(Kind::Kwarg, vec![Child::Sym(name_of(&n.name()))], Some(nr))
                })
            }
            P::RequiredParameterNode { .. } => Some(self.token_sym(Kind::Arg, loc)),
            P::RestParameterNode { .. } => node.as_rest_parameter_node().map(|n| {
                let op = r(&n.operator_loc());
                match n.name_loc().map(|l| r(&l)) {
                    Some(nr) => self.n(
                        Kind::Restarg,
                        vec![Child::Sym(self.slice(nr))],
                        Some(join(op, nr)),
                    ),
                    None => self.n(Kind::Restarg, vec![], Some(op)),
                }
            }),
            P::BlockParametersNode { .. } => node.as_block_parameters_node().map(|n| {
                let list = self.block_parameters(&n);
                self.args(
                    n.opening_loc().map(|l| r(&l)),
                    list,
                    n.closing_loc().map(|l| r(&l)),
                )
            }),
            // Read through their parents; an error recovery node only comes
            // with a syntax error.
            P::ArgumentsNode { .. }
            | P::ParametersNode { .. }
            | P::BlockNode { .. }
            | P::RescueNode { .. }
            | P::EnsureNode { .. }
            | P::ImplicitNode { .. }
            | P::ImplicitRestNode { .. }
            | P::ErrorRecoveryNode { .. } => None,
            P::ParenthesesNode { .. } => node.as_parentheses_node().map(|n| {
                let body = self.body_bare(n.body());
                self.begin(r(&n.opening_loc()), body, r(&n.closing_loc()))
            }),
            P::PinnedExpressionNode { .. } => node.as_pinned_expression_node().map(|n| {
                let parts = self.with(None, None, Some(false), |s| s.visit(&n.expression()));
                let inner = self.begin(r(&n.lparen_loc()), (parts, false), r(&n.rparen_loc()));
                let range = join_opt(Some(r(&n.operator_loc())), expr(&inner));
                self.n(Kind::Pin, vec![Child::Node(inner)], range)
            }),
            P::PinnedVariableNode { .. } => node.as_pinned_variable_node().map(|n| {
                let var = self.visit(&n.variable());
                let range = join_opt(Some(r(&n.operator_loc())), expr_opt(var.as_ref()));
                self.n(Kind::Pin, vec![opt(var)], range)
            }),
            P::PostExecutionNode { .. } => node.as_post_execution_node().map(|n| {
                let body = self.statements(n.statements());
                let range = join(r(&n.keyword_loc()), r(&n.closing_loc()));
                self.n(Kind::Postexe, vec![opt(body)], Some(range))
            }),
            P::PreExecutionNode { .. } => node.as_pre_execution_node().map(|n| {
                let body = self.statements(n.statements());
                let range = join(r(&n.keyword_loc()), r(&n.closing_loc()));
                self.n(Kind::Preexe, vec![opt(body)], Some(range))
            }),
            P::ProgramNode { .. } => node
                .as_program_node()
                .and_then(|n| self.statements(Some(n.statements()))),
            P::RegularExpressionNode { .. } => node.as_regular_expression_node().map(|n| {
                self.regexp_literal(
                    r(&n.opening_loc()),
                    r(&n.content_loc()),
                    n.unescaped(),
                    r(&n.closing_loc()),
                )
            }),
            P::MatchLastLineNode { .. } => node.as_match_last_line_node().map(|n| {
                self.regexp_literal(
                    r(&n.opening_loc()),
                    r(&n.content_loc()),
                    n.unescaped(),
                    r(&n.closing_loc()),
                )
            }),
            P::RescueModifierNode { .. } => node.as_rescue_modifier_node().and_then(|n| {
                let expression = self.visit(&n.expression());
                let rescue = self.visit(&n.rescue_expression());
                let body = self.rescue_body(r(&n.keyword_loc()), None, None, None, rescue);
                self.begin_body((expression, false), vec![body], None, None, None, None)
                    .0
            }),
            P::ShareableConstantNode { .. } => node
                .as_shareable_constant_node()
                .and_then(|n| self.visit(&n.write())),
            P::SourceEncodingNode { .. } => {
                let inner = self.n(
                    Kind::Const,
                    vec![Child::Nil, Child::Sym("Encoding".into())],
                    None,
                );
                Some(self.n(
                    Kind::Const,
                    vec![Child::Node(inner), Child::Sym("UTF_8".into())],
                    Some(loc),
                ))
            }
            P::SourceFileNode { .. } => Some(self.n(
                Kind::Str,
                vec![Child::Str(self.file.origin.clone())],
                Some(loc),
            )),
            P::SourceLineNode { .. } => Some(self.n(
                Kind::Int,
                vec![Child::Lit(self.line_of(loc.0).to_string())],
                Some(loc),
            )),
            P::SplatNode { .. } => node.as_splat_node().map(|n| {
                let op = r(&n.operator_loc());
                let expression = n.expression();
                if expression.is_none() && self.forwarding.rest {
                    self.n(Kind::ForwardedRestarg, vec![], Some(op))
                } else if self.in_destructure {
                    match expression.map(|e| node_r(&e)) {
                        Some(nr) => self.n(
                            Kind::Restarg,
                            vec![Child::Sym(self.slice(nr))],
                            Some(join(op, nr)),
                        ),
                        None => self.n(Kind::Restarg, vec![], Some(op)),
                    }
                } else if self.in_pattern {
                    self.match_rest(op, expression.map(|e| node_r(&e)))
                } else {
                    let value = self.visit_opt(expression);
                    self.unary(Kind::Splat, op, value)
                }
            }),
            P::StatementsNode { .. } => node
                .as_statements_node()
                .and_then(|n| self.statements(Some(n))),
            P::StringNode { .. } => node.as_string_node().map(|n| self.string(&n)),
            P::SuperNode { .. } => node.as_super_node().map(|n| {
                let mut args = self.arguments(n.arguments());
                let mut block = n.block();
                if let Some(b) = block
                    .as_ref()
                    .filter(|b| b.as_block_argument_node().is_some())
                {
                    args.extend(self.visit(b));
                    block = None;
                }
                let call = self.keyword_cmd(
                    Kind::Super,
                    r(&n.keyword_loc()),
                    n.rparen_loc().map(|l| r(&l)),
                    args,
                );
                match block.and_then(|b| b.as_block_node()) {
                    Some(b) => self.visit_block(call, &b),
                    None => call,
                }
            }),
            P::SymbolNode { .. } => node.as_symbol_node().map(|n| self.symbol(&n)),
            P::UndefNode { .. } => node.as_undef_node().map(|n| {
                let names = self.visit_all(&n.names());
                self.keyword_cmd(Kind::Undef, r(&n.keyword_loc()), None, names)
            }),
            P::UntilNode { .. } => node.as_until_node().and_then(|n| {
                let cond = self.visit(&n.predicate())?;
                let body = self.statements(n.statements());
                let keyword = r(&n.until_keyword_loc());
                if loc.0 == keyword.0 {
                    Some(self.while_loop(
                        Kind::Until,
                        keyword,
                        cond,
                        body,
                        n.end_keyword_loc().map(|l| r(&l)),
                    ))
                } else {
                    Some(self.while_mod(Kind::Until, body, cond))
                }
            }),
            P::WhileNode { .. } => node.as_while_node().and_then(|n| {
                let cond = self.visit(&n.predicate())?;
                let body = self.statements(n.statements());
                let keyword = r(&n.while_keyword_loc());
                if loc.0 == keyword.0 {
                    Some(self.while_loop(
                        Kind::While,
                        keyword,
                        cond,
                        body,
                        n.end_keyword_loc().map(|l| r(&l)),
                    ))
                } else {
                    Some(self.while_mod(Kind::While, body, cond))
                }
            }),
            P::WhenNode { .. } => node.as_when_node().map(|n| {
                let mut children = nodes(self.visit_all(&n.conditions()));
                children.push(opt(self.statements(n.statements())));
                let range = Self::keyword_map(r(&n.when_keyword_loc()), &children, None);
                self.n(Kind::When, children, Some(range))
            }),
            P::XStringNode { .. } => node.as_x_string_node().map(|n| {
                let opening = r(&n.opening_loc());
                let content = r(&n.content_loc());
                if self.bytes(opening).starts_with(b"<<") {
                    let parts = vec![HeredocPart::Content {
                        loc: content,
                        unescaped: n.unescaped(),
                    }];
                    return self.heredoc(opening, &parts, true);
                }
                let parts = self.literal_parts(n.unescaped(), content, Some(self.bytes(opening)));
                self.xstring_compose(Some(opening), parts, Some(r(&n.closing_loc())))
            }),
            P::YieldNode { .. } => node.as_yield_node().map(|n| {
                let args = self.arguments(n.arguments());
                self.keyword_cmd(
                    Kind::Yield,
                    r(&n.keyword_loc()),
                    n.rparen_loc().map(|l| r(&l)),
                    args,
                )
            }),
        }
    }

    // ----- the translator, one function per larger construct ---------------

    fn arguments(&mut self, node: Option<pm::ArgumentsNode<'_>>) -> Vec<Node> {
        node.map_or_else(Vec::new, |a| self.visit_all(&a.arguments()))
    }

    /// ref: compiler.rb#visit_alias_method_node, #visit_alias_global_variable_node
    fn alias(&mut self, keyword: R, new_name: &pm::Node<'_>, old_name: &pm::Node<'_>) -> Node {
        let to = self.visit(new_name);
        let from = self.visit(old_name);
        self.keyword_cmd(
            Kind::Alias,
            keyword,
            None,
            to.into_iter().chain(from).collect(),
        )
    }

    /// `x op= value` for a variable or constant `x`.
    fn var_op_assign(&mut self, lhs: Node, op: R, value: &pm::Node<'_>) -> Node {
        let value = self.visit(value);
        let op = self.bytes(op);
        self.op_assign(lhs, op.strip_suffix(b"=").unwrap_or(op), value)
    }

    /// ref: compiler.rb#visit_constant_read_node, default.rb#const_fetch
    fn constant(&self, scope: Option<Node>, name: String, name_r: R, start: R) -> Node {
        let range = join_opt(expr_opt(scope.as_ref()), Some(join(start, name_r)));
        self.n(Kind::Const, vec![opt(scope), Child::Sym(name)], range)
    }

    fn constant_path_node(&mut self, node: &pm::ConstantPathNode<'_>) -> Node {
        self.constant_path(
            node.parent(),
            node.name(),
            r(&node.delimiter_loc()),
            r(&node.name_loc()),
        )
    }

    /// ref: compiler.rb#visit_constant_path_node
    fn constant_path(
        &mut self,
        parent: Option<pm::Node<'_>>,
        name: Option<pm::ConstantId<'_>>,
        delimiter: R,
        name_r: R,
    ) -> Node {
        let name = name.map_or_else(|| self.slice(name_r), |id| name_of(&id));
        match parent {
            None => {
                let cbase = self.n(Kind::Cbase, vec![], Some(delimiter));
                self.constant(Some(cbase), name, name_r, name_r)
            }
            Some(p) => {
                let scope = self.visit(&p);
                self.constant(scope, name, name_r, name_r)
            }
        }
    }

    /// ref: compiler.rb#visit_array_node
    fn array_node(&mut self, node: &pm::ArrayNode<'_>) -> Node {
        let opening = node.opening_loc().map(|l| r(&l));
        let closing = node.closing_loc().map(|l| r(&l));
        let opening_text = opening.map(|o| self.bytes(o));
        let percent =
            opening_text.is_some_and(|o| starts_with_any(o, &[b"%w", b"%W", b"%i", b"%I"]));
        let elements = if percent {
            let mut out = vec![];
            for element in &node.elements() {
                if let Some(s) = element.as_string_node() {
                    let content = r(&s.content_loc());
                    if self.bytes(content).contains(&b'\n') {
                        out.extend(self.line_continuations(
                            s.unescaped(),
                            self.bytes(content),
                            content.0,
                            opening_text,
                        ));
                    } else {
                        out.push(self.string_internal(s.unescaped(), content));
                    }
                } else if let Some(s) = element.as_interpolated_string_node() {
                    let parts = self.interpolation(&s.parts(), opening_text);
                    out.push(self.string_compose(
                        s.opening_loc().map(|l| r(&l)),
                        parts,
                        s.closing_loc().map(|l| r(&l)),
                    ));
                } else {
                    out.extend(self.visit(&element));
                }
            }
            out
        } else {
            self.visit_all(&node.elements())
        };
        self.array(opening, elements, closing)
    }

    /// ref: compiler.rb#visit_array_pattern_node
    fn array_pattern_node(&mut self, node: &pm::ArrayPatternNode<'_>) -> Node {
        let mut elements: Vec<pm::Node<'_>> = node.requireds().iter().collect();
        let implicit_rest = node.rest().and_then(|r| r.as_implicit_rest_node());
        if let Some(rest) = node.rest().filter(|_| implicit_rest.is_none()) {
            elements.push(rest);
        }
        elements.extend(node.posts().iter());
        let mut visited = self.visit_vec(&elements);
        if let Some(comma) = implicit_rest
            && let Some(last) = visited.pop()
        {
            let range = join_opt(expr(&last), Some(r(&comma.location())));
            visited.push(self.n(Kind::MatchWithTrailingComma, vec![Child::Node(last)], range));
        }
        let opening = node.opening_loc().map(|l| r(&l));
        let closing = node.closing_loc().map(|l| r(&l));
        match node.constant().and_then(|c| self.visit(&c)) {
            Some(constant) => {
                let pattern = if visited.is_empty() {
                    self.array_pattern(opening, visited, closing)
                } else {
                    self.array_pattern(None, visited, None)
                };
                self.const_pattern(constant, pattern, closing)
            }
            None => self.array_pattern(opening, visited, closing),
        }
    }

    /// ref: compiler.rb#visit_assoc_node
    fn assoc(&mut self, node: &pm::AssocNode<'_>) -> Option<Node> {
        let key = node.key();
        let value = node.value();
        if let Some(implicit) = value.as_implicit_node() {
            if self.in_pattern {
                if let Some(sym) = key.as_symbol_node() {
                    let Some(opening) = sym.opening_loc() else {
                        return Some(self.match_var(lossy(sym.unescaped()), node_r(&key)));
                    };
                    let content = r(&sym.content_loc());
                    let s = self.string_internal(sym.unescaped(), content);
                    return Some(self.match_hash_var_from_str(
                        r(&opening),
                        s,
                        sym.closing_loc().map(|l| r(&l)),
                    ));
                }
                let opening = key
                    .as_interpolated_symbol_node()
                    .and_then(|k| k.opening_loc());
                let closing = key
                    .as_interpolated_symbol_node()
                    .and_then(|k| k.closing_loc());
                let parts = key
                    .as_interpolated_symbol_node()
                    .map_or_else(Vec::new, |k| self.visit_all(&k.parts()));
                let first = parts.into_iter().next()?;
                return Some(self.match_hash_var_from_str(
                    opening.map_or(node_r(&key), |l| r(&l)),
                    first,
                    closing.map(|l| r(&l)),
                ));
            }
            let inner = implicit.value();
            let sym = key.as_symbol_node()?;
            let content = r(&sym.content_loc());
            let implicit_value = if let Some(call) = inner.as_call_node() {
                let message = call.message_loc().map(|l| r(&l));
                let name = name_of(&call.name());
                self.call_method(None, false, message.map(|m| (name, m)), None, vec![])
            } else if let Some(c) = inner.as_constant_read_node() {
                self.constant(None, name_of(&c.name()), content, content)
            } else {
                let name = inner
                    .as_local_variable_read_node()
                    .map_or_else(|| self.slice(content), |l| name_of(&l.name()));
                self.n(Kind::Lvar, vec![Child::Sym(name)], Some(content))
            };
            return Some(self.pair_keyword(sym.unescaped(), node_r(&key), implicit_value));
        }
        if node.operator_loc().is_some() {
            let k = self.visit(&key)?;
            let v = self.visit(&value)?;
            return Some(self.binary(Kind::Pair, k, v));
        }
        if let Some(sym) = key.as_symbol_node().filter(|s| s.opening_loc().is_none()) {
            let v = self.visit(&value)?;
            return Some(self.pair_keyword(sym.unescaped(), node_r(&key), v));
        }
        let (opening, closing, parts) = if let Some(sym) = key.as_symbol_node() {
            let content = r(&sym.content_loc());
            let opening = sym.opening_loc().map(|l| r(&l));
            let text = self.bytes(content);
            let parts = if text.is_empty() {
                vec![]
            } else if text.contains(&b'\n') {
                self.line_continuations(
                    sym.unescaped(),
                    text,
                    content.0,
                    opening.map(|o| self.bytes(o)),
                )
            } else {
                vec![self.string_internal(sym.unescaped(), content)]
            };
            (opening, sym.closing_loc().map(|l| r(&l)), parts)
        } else if let Some(sym) = key.as_interpolated_symbol_node() {
            let parts = self.visit_all(&sym.parts());
            (
                sym.opening_loc().map(|l| r(&l)),
                sym.closing_loc().map(|l| r(&l)),
                parts,
            )
        } else {
            let k = self.visit(&key)?;
            let v = self.visit(&value)?;
            return Some(self.binary(Kind::Pair, k, v));
        };
        let v = self.visit(&value)?;
        let key_r = node_r(&key);
        Some(self.pair_quoted(opening.unwrap_or(key_r), parts, closing.unwrap_or(key_r), v))
    }

    /// ref: default.rb#match_hash_var_from_str
    fn match_hash_var_from_str(&self, begin: R, string: Node, end: Option<R>) -> Node {
        if string.is(Kind::Begin) {
            if let Some(first) = string.children.into_iter().find_map(|c| match c {
                Child::Node(n) => Some(n),
                _ => None,
            }) {
                return self.match_hash_var_from_str(begin, first, end);
            }
            return self.match_var(String::new(), begin);
        }
        let name = string.child_str(0).unwrap_or("").to_string();
        let range = join_opt(join_opt(Some(begin), expr(&string)), end);
        self.n(Kind::MatchVar, vec![Child::Sym(name)], range)
    }

    /// ref: compiler.rb#visit_call_node
    fn call(&mut self, node: &pm::CallNode<'_>) -> Node {
        let name = name_of(&node.name());
        let mut arguments: Vec<pm::Node<'_>> = node
            .arguments()
            .map_or_else(Vec::new, |a| a.arguments().iter().collect());
        if let Some(b) = node
            .block()
            .filter(|b| b.as_block_argument_node().is_some())
        {
            arguments.push(b);
        }
        let block = node.block().and_then(|b| b.as_block_node());
        let opening = node.opening_loc().map(|l| r(&l));
        let closing = node.closing_loc().map(|l| r(&l));
        let message = node.message_loc().map(|l| r(&l));

        if node.call_operator_loc().is_none() {
            match name.as_str() {
                "-@" | "+@" if arguments.is_empty() && block.is_none() => {
                    if let Some(folded) = self.signed_literal(node, name == "-@") {
                        return folded;
                    }
                }
                "!" => {
                    let receiver = self.visit_opt(node.receiver());
                    let not_t = message.unwrap_or_else(|| node_r(&node.as_node()));
                    let call = self.not_op(not_t, opening, receiver, closing);
                    return self.with_block(call, block.as_ref());
                }
                "=~" => {
                    if let Some(receiver) = node
                        .receiver()
                        .filter(|r| r.as_regular_expression_node().is_some())
                    {
                        let recv = self.visit(&receiver);
                        let arg = node
                            .arguments()
                            .and_then(|a| a.arguments().first())
                            .and_then(|a| self.visit(&a));
                        if let Some(recv) = recv {
                            return self.match_op(recv, arg);
                        }
                    }
                }
                "[]" => {
                    let receiver = self.visit_opt(node.receiver());
                    let args = self.visit_vec(&arguments);
                    let end = closing.unwrap_or_else(|| node_r(&node.as_node()));
                    let call = self.index(receiver, "[]", args, end);
                    return self.with_block(call, block.as_ref());
                }
                "[]=" => {
                    let message_text = message.map(|m| self.bytes(m));
                    if message_text != Some(b"[]=".as_slice())
                        && node.arguments().is_some()
                        && block.is_none()
                        && !node.is_safe_navigation()
                    {
                        let mut args: Vec<pm::Node<'_>> = node
                            .arguments()
                            .map_or_else(Vec::new, |a| a.arguments().iter().collect());
                        let value = args.pop();
                        if let Some(b) = node.block() {
                            args.push(b);
                        }
                        let receiver = self.visit_opt(node.receiver());
                        let args = self.visit_vec(&args);
                        let end = closing.unwrap_or_else(|| node_r(&node.as_node()));
                        let lhs = self.index(receiver, "[]=", args, end);
                        let value = self.visit_opt(value);
                        return self.assign(lhs, value);
                    }
                }
                _ => {}
            }
        }

        let csend = node
            .call_operator_loc()
            .is_some_and(|l| self.bytes(r(&l)) == b"&.");
        let message_text = message.map(|m| self.bytes(m));
        let call = if name.ends_with('=')
            && !message_text.is_some_and(|m| m.ends_with(b"="))
            && node.arguments().is_some()
            && block.is_none()
        {
            let receiver = self.visit_opt(node.receiver());
            let lhs = self.attr_asgn(receiver, csend, message.unwrap_or_default());
            let value = node
                .arguments()
                .and_then(|a| a.arguments().last())
                .and_then(|a| self.visit(&a));
            self.assign(lhs, value)
        } else {
            let receiver = self.visit_opt(node.receiver());
            let args = self.visit_vec(&arguments);
            self.call_method(receiver, csend, message.map(|m| (name, m)), closing, args)
        };
        self.with_block(call, block.as_ref())
    }

    /// `- 1` and `- 1.abs`: the gem's lexer reads a sign before a number as
    /// part of it (`tUMINUS_NUM`) even with blanks in between, so the number
    /// is negative and starts at the sign. Prism calls `-@` on the number.
    fn signed_literal(&mut self, node: &pm::CallNode<'_>, negative: bool) -> Option<Node> {
        let message = node.message_loc().map(|l| r(&l))?;
        let mut cur = node.receiver()?;
        loop {
            if is_unsigned_number(&cur, self) {
                break;
            }
            let call = cur
                .as_call_node()
                .filter(|c| c.call_operator_loc().is_some())?;
            cur = call.receiver()?;
        }
        let mut receiver = self.visit_opt(node.receiver())?;
        if !self.fold_sign(&mut receiver, negative, message.0) {
            return None;
        }
        Some(receiver)
    }

    /// Moves the sign at `start` into the number at the bottom of the chain
    /// of calls, and widens every node on the way to start there.
    fn fold_sign(&self, node: &mut Node, negative: bool, start: u32) -> bool {
        let folded = match node.kind {
            Kind::Int | Kind::Float | Kind::Rational | Kind::Complex => {
                if negative && let Some(Child::Lit(value)) = node.children.first_mut() {
                    *value = negate_literal(value);
                }
                true
            }
            Kind::Send | Kind::Csend | Kind::Block | Kind::Numblock => {
                match node.children.first_mut() {
                    Some(Child::Node(inner)) => self.fold_sign(inner, negative, start),
                    _ => false,
                }
            }
            _ => false,
        };
        if folded {
            node.loc = self.loc(Some((start, node.loc.end)));
        }
        folded
    }

    fn with_block(&mut self, call: Node, block: Option<&pm::BlockNode<'_>>) -> Node {
        match block {
            Some(b) => self.visit_block(call, b),
            None => call,
        }
    }

    /// The receiver side of `recv.name op= value`.
    fn call_lhs(
        &mut self,
        receiver: Option<pm::Node<'_>>,
        call_operator: Option<pm::Location<'_>>,
        message: Option<pm::Location<'_>>,
        read_name: &str,
    ) -> Node {
        let receiver = self.visit_opt(receiver);
        let csend = call_operator.is_some_and(|l| self.bytes(r(&l)) == b"&.");
        let selector = message.map(|m| (read_name.to_string(), r(&m)));
        self.call_method(receiver, csend, selector, None, vec![])
    }

    /// The receiver side of `recv[args] op= value`, and `recv[args]` as a
    /// target.
    fn index_lhs(
        &mut self,
        receiver: Option<pm::Node<'_>>,
        arguments: Option<pm::ArgumentsNode<'_>>,
        block: Option<pm::BlockArgumentNode<'_>>,
        closing: R,
        name: &str,
    ) -> Node {
        let receiver = self.visit_opt(receiver);
        let mut args = self.arguments(arguments);
        if let Some(b) = block {
            args.extend(self.visit(&b.as_node()));
        }
        self.index(receiver, name, args, closing)
    }

    /// ref: compiler.rb#visit_block
    fn visit_block(&mut self, call: Node, block: &pm::BlockNode<'_>) -> Node {
        let args = self.block_args(block.parameters());
        let body = self.body(block.body());
        self.block(call, args, body, r(&block.closing_loc()))
    }

    fn block_args(&mut self, parameters: Option<pm::Node<'_>>) -> BlockArgs {
        let Some(params) = parameters else {
            return BlockArgs::Args(self.args(None, vec![], None));
        };
        if let Some(n) = params.as_numbered_parameters_node() {
            return BlockArgs::Numbered(n.maximum());
        }
        if params.as_it_parameters_node().is_some() {
            return BlockArgs::Args(self.args(None, vec![], None));
        }
        match params.as_block_parameters_node() {
            Some(bp) => {
                let list = self.block_parameters(&bp);
                BlockArgs::Args(self.args(
                    bp.opening_loc().map(|l| r(&l)),
                    list,
                    bp.closing_loc().map(|l| r(&l)),
                ))
            }
            None => BlockArgs::Args(self.args(None, vec![], None)),
        }
    }

    /// ref: compiler.rb#visit_block_parameters_node
    fn block_parameters(&mut self, node: &pm::BlockParametersNode<'_>) -> Vec<Node> {
        let mut list = node
            .parameters()
            .map_or_else(Vec::new, |p| self.parameters(&p));
        list.extend(self.visit_all(&node.locals()));
        list
    }

    /// ref: compiler.rb#visit_parameters_node
    fn parameters(&mut self, node: &pm::ParametersNode<'_>) -> Vec<Node> {
        let mut params = vec![];
        for required in &node.requireds() {
            params.extend(self.destructured(&required));
        }
        params.extend(self.visit_all(&node.optionals()));
        if let Some(rest) = node.rest().filter(|r| r.as_implicit_rest_node().is_none()) {
            params.extend(self.visit(&rest));
        }
        for post in &node.posts() {
            params.extend(self.destructured(&post));
        }
        params.extend(self.visit_all(&node.keywords()));
        params.extend(self.visit_opt(node.keyword_rest()));
        params.extend(self.visit_opt(node.block()));
        params
    }

    fn destructured(&mut self, node: &pm::Node<'_>) -> Option<Node> {
        if node.as_required_parameter_node().is_some() {
            self.visit(node)
        } else {
            self.with(None, Some(true), None, |s| s.visit(node))
        }
    }

    /// ref: compiler.rb#find_forwarding
    fn find_forwarding(parameters: Option<&pm::ParametersNode<'_>>) -> Forwarding {
        let Some(p) = parameters else {
            return Forwarding::default();
        };
        Forwarding {
            rest: p
                .rest()
                .and_then(|r| r.as_rest_parameter_node())
                .is_some_and(|r| r.name().is_none()),
            kwrest: p
                .keyword_rest()
                .and_then(|r| r.as_keyword_rest_parameter_node())
                .is_some_and(|r| r.name().is_none()),
        }
    }

    /// ref: compiler.rb#visit_def_node
    fn def(&mut self, node: &pm::DefNode<'_>) -> Node {
        let params = node.parameters();
        let list = params
            .as_ref()
            .map_or_else(Vec::new, |p| self.parameters(p));
        let args = self.args(
            node.lparen_loc().map(|l| r(&l)),
            list,
            node.rparen_loc().map(|l| r(&l)),
        );
        let forwarding = Self::find_forwarding(params.as_ref());
        let body = self.with(Some(forwarding), None, None, |s| s.body(node.body()));
        let keyword = r(&node.def_keyword_loc());
        let name = self.slice(r(&node.name_loc()));
        let range = if node.equal_loc().is_some() {
            join_opt(Some(keyword), expr_opt(body.as_ref()))
        } else {
            join_opt(Some(keyword), node.end_keyword_loc().map(|l| r(&l)))
        };
        match node.receiver() {
            Some(receiver) => {
                let definee = match receiver.as_parentheses_node() {
                    Some(p) => self.body(p.body()),
                    None => self.visit(&receiver),
                };
                self.n(
                    Kind::Defs,
                    vec![opt(definee), Child::Sym(name), Child::Node(args), opt(body)],
                    range,
                )
            }
            None => self.n(
                Kind::Def,
                vec![Child::Sym(name), Child::Node(args), opt(body)],
                range,
            ),
        }
    }

    /// ref: compiler.rb#visit_defined_node
    fn defined(&mut self, node: &pm::DefinedNode<'_>) -> Node {
        let keyword = r(&node.keyword_loc());
        let lparen = node.lparen_loc().map(|l| r(&l));
        let rparen = node.rparen_loc().map(|l| r(&l));
        let value = self.visit(&node.value());
        if let (Some(lp), Some(rp)) = (lparen, rparen)
            && self.bytes((keyword.0, lp.1)).contains(&b'\n')
        {
            let inner = self.begin(lp, (value, false), rp);
            return self.keyword_cmd(Kind::Defined, keyword, None, vec![inner]);
        }
        self.keyword_cmd(Kind::Defined, keyword, rparen, value.into_iter().collect())
    }

    /// ref: compiler.rb#visit_begin_node
    fn begin_node(&mut self, node: &pm::BeginNode<'_>) -> (Option<Node>, bool) {
        let mut rescue_bodies = vec![];
        let mut clause = node.rescue_clause();
        while let Some(rc) = clause {
            let keyword = r(&rc.keyword_loc());
            let exceptions = rc.exceptions();
            let find_start = rc
                .reference()
                .map(|n| node_r(&n).1)
                .or_else(|| exceptions.last().map(|e| node_r(&e).1))
                .unwrap_or(keyword.1);
            let find_end = rc
                .statements()
                .map(|s| r(&s.location()).0)
                .or_else(|| rc.subsequent().map(|s| r(&s.location()).0))
                .or_else(|| node.else_clause().map(|e| r(&e.location()).0))
                .or_else(|| node.ensure_clause().map(|e| r(&e.location()).0))
                .or_else(|| node.end_keyword_loc().map(|l| l.start()))
                .unwrap_or(find_start + 1);
            let exc_list = if exceptions.is_empty() {
                None
            } else {
                let list = self.visit_all(&exceptions);
                Some(self.array(None, list, None))
            };
            let exc_var = self.visit_opt(rc.reference());
            // The translator only looks for a semicolon; the gem's grammar
            // also takes a `then`.
            let then_t = rc
                .then_keyword_loc()
                .map(|l| r(&l))
                .or_else(|| self.semicolon(find_start, Some(find_end)));
            let body = self.statements(rc.statements());
            rescue_bodies.push(self.rescue_body(keyword, exc_list, exc_var, then_t, body));
            clause = rc.subsequent();
        }
        let statements = self.statements_bare(node.statements());
        let else_clause = node.else_clause();
        let else_t = else_clause.as_ref().map(|e| r(&e.else_keyword_loc()));
        let else_ = else_clause.and_then(|e| self.statements(e.statements()));
        let ensure_clause = node.ensure_clause();
        let ensure_t = ensure_clause.as_ref().map(|e| r(&e.ensure_keyword_loc()));
        let ensure_ = ensure_clause.and_then(|e| self.statements(e.statements()));
        let body = self.begin_body(statements, rescue_bodies, else_t, else_, ensure_t, ensure_);
        match node.begin_keyword_loc() {
            Some(begin) => (
                Some(self.begin_keyword(r(&begin), body, node.end_keyword_loc().map(|l| r(&l)))),
                false,
            ),
            None => body,
        }
    }

    /// ref: compiler.rb#visit_if_node
    fn if_node(&mut self, node: &pm::IfNode<'_>) -> Option<Node> {
        let loc = node_r(&node.as_node());
        let cond = self.visit(&node.predicate())?;
        let Some(if_keyword) = node.if_keyword_loc().map(|l| r(&l)) else {
            // A ternary. ref: default.rb#ternary
            let if_true = self.statements(node.statements());
            let if_false = self.visit_opt(node.subsequent());
            let range = join_opt(expr(&cond), expr_opt(if_false.as_ref()));
            return Some(self.n(
                Kind::If,
                vec![
                    Child::Node(check_condition(cond, self)),
                    opt(if_true),
                    opt(if_false),
                ],
                range,
            ));
        };
        let if_true = self.statements(node.statements());
        let if_false = self.visit_opt(node.subsequent());
        if if_keyword.0 != loc.0 {
            return Some(self.condition_mod(if_true, if_false, cond));
        }
        let then_t = match node.then_keyword_loc() {
            Some(t) => Some(r(&t)),
            None => {
                let next = node
                    .statements()
                    .map(|s| r(&s.location()).0)
                    .or_else(|| node.subsequent().map(|s| node_r(&s).0))
                    .or_else(|| node.end_keyword_loc().map(|l| l.start()));
                expr(&cond).and_then(|c| self.semicolon(c.1, next))
            }
        };
        let else_t = node.subsequent().and_then(|s| {
            s.as_if_node()
                .and_then(|i| i.if_keyword_loc())
                .or_else(|| s.as_else_node().map(|e| e.else_keyword_loc()))
                .map(|l| r(&l))
        });
        let end = if self.bytes(if_keyword) == b"elsif" {
            None
        } else {
            node.end_keyword_loc().map(|l| r(&l))
        };
        Some(self.condition(if_keyword, cond, then_t, if_true, else_t, if_false, end))
    }

    /// ref: compiler.rb#visit_unless_node
    fn unless_node(&mut self, node: &pm::UnlessNode<'_>) -> Option<Node> {
        let loc = node_r(&node.as_node());
        let keyword = r(&node.unless_keyword_loc());
        let cond = self.visit(&node.predicate())?;
        let body = self.statements(node.statements());
        let else_clause = node.else_clause();
        let else_ = else_clause
            .as_ref()
            .and_then(|e| self.statements(e.statements()));
        if keyword.0 != loc.0 {
            return Some(self.condition_mod(else_, body, cond));
        }
        let then_t = match node.then_keyword_loc() {
            Some(t) => Some(r(&t)),
            None => {
                let next = node
                    .statements()
                    .map(|s| r(&s.location()).0)
                    .or_else(|| else_clause.as_ref().map(|e| r(&e.location()).0))
                    .or_else(|| node.end_keyword_loc().map(|l| l.start()));
                expr(&cond).and_then(|c| self.semicolon(c.1, next))
            }
        };
        let else_t = else_clause.as_ref().map(|e| r(&e.else_keyword_loc()));
        Some(self.condition(
            keyword,
            cond,
            then_t,
            else_,
            else_t,
            body,
            node.end_keyword_loc().map(|l| r(&l)),
        ))
    }

    /// ref: compiler.rb#visit_in_node
    fn in_node(&mut self, node: &pm::InNode<'_>) -> Node {
        let pattern_node = node.pattern();
        let (pattern, guard) = if let Some(i) = pattern_node.as_if_node() {
            let pattern = self.with(None, None, Some(true), |s| s.statements(i.statements()));
            let pred = self.visit(&i.predicate());
            let keyword = i.if_keyword_loc().map_or(node_r(&pattern_node), |l| r(&l));
            let range = join_opt(Some(keyword), expr_opt(pred.as_ref()));
            (pattern, Some(self.n(Kind::IfGuard, vec![opt(pred)], range)))
        } else if let Some(u) = pattern_node.as_unless_node() {
            let pattern = self.with(None, None, Some(true), |s| s.statements(u.statements()));
            let pred = self.visit(&u.predicate());
            let range = join_opt(Some(r(&u.unless_keyword_loc())), expr_opt(pred.as_ref()));
            (
                pattern,
                Some(self.n(Kind::UnlessGuard, vec![opt(pred)], range)),
            )
        } else {
            let pattern = self.with(None, None, Some(true), |s| s.visit(&pattern_node));
            (pattern, None)
        };
        let body = self.statements(node.statements());
        let children = vec![opt(pattern), opt(guard), opt(body)];
        let compact: Vec<Child> = children.iter().filter(|c| !c.is_nil()).cloned().collect();
        let range = Self::keyword_map(r(&node.in_keyword_loc()), &compact, None);
        self.n(Kind::InPattern, children, Some(range))
    }

    /// ref: compiler.rb#visit_lambda_node
    fn lambda(&mut self, node: &pm::LambdaNode<'_>) -> Node {
        let operator = r(&node.operator_loc());
        let call = self.n(Kind::Lambda, vec![], Some(operator));
        let args = match node.parameters() {
            None => BlockArgs::Args(self.args(None, vec![], None)),
            Some(p) => {
                if let Some(n) = p.as_numbered_parameters_node() {
                    BlockArgs::Numbered(n.maximum())
                } else if let Some(bp) = p.as_block_parameters_node() {
                    let list = self.block_parameters(&bp);
                    BlockArgs::Args(self.args(
                        bp.opening_loc().map(|l| r(&l)),
                        list,
                        bp.closing_loc().map(|l| r(&l)),
                    ))
                } else {
                    BlockArgs::Args(self.args(None, vec![], None))
                }
            }
        };
        let body = self.body(node.body());
        self.block(call, args, body, r(&node.closing_loc()))
    }

    /// ref: compiler.rb#visit_string_node
    fn string(&mut self, node: &pm::StringNode<'_>) -> Node {
        let opening = node.opening_loc().map(|l| r(&l));
        let closing = node.closing_loc().map(|l| r(&l));
        let content = r(&node.content_loc());
        let opening_text = opening.map(|o| self.bytes(o));
        if opening_text.is_some_and(|o| o.starts_with(b"<<")) {
            let parts = vec![HeredocPart::Content {
                loc: content,
                unescaped: node.unescaped(),
            }];
            return self.heredoc(opening.unwrap_or(content), &parts, false);
        }
        if opening_text == Some(b"?".as_slice()) {
            let loc = node_r(&node.as_node());
            return self.n(
                Kind::Str,
                vec![Child::Str(string_value(node.unescaped()))],
                Some(loc),
            );
        }
        if opening_text.is_some_and(|o| o.starts_with(b"%")) && node.unescaped().is_empty() {
            return self.string_compose(opening, vec![], closing);
        }
        let parts = if self.bytes(content).contains(&b'\n') {
            self.line_continuations(
                node.unescaped(),
                self.bytes(content),
                content.0,
                opening_text,
            )
        } else {
            vec![self.string_internal(node.unescaped(), content)]
        };
        self.string_compose(opening, parts, closing)
    }

    /// ref: compiler.rb#visit_interpolated_string_node
    fn interpolated_string(&mut self, node: &pm::InterpolatedStringNode<'_>) -> Node {
        let opening = node.opening_loc().map(|l| r(&l));
        let opening_text = opening.map(|o| self.bytes(o));
        if let Some(o) = opening.filter(|_| opening_text.is_some_and(|t| t.starts_with(b"<<"))) {
            let parts: Vec<HeredocPart<'_>> = node.parts().iter().map(HeredocPart::Prism).collect();
            return self.heredoc(o, &parts, false);
        }
        let parts = self.interpolation(&node.parts(), opening_text);
        self.string_compose(opening, parts, node.closing_loc().map(|l| r(&l)))
    }

    /// ref: compiler.rb#visit_symbol_node
    fn symbol(&mut self, node: &pm::SymbolNode<'_>) -> Node {
        let loc = node_r(&node.as_node());
        let opening = node.opening_loc().map(|l| r(&l));
        let value = Child::Sym(lossy(node.unescaped()));
        let Some(closing) = node.closing_loc().map(|l| r(&l)) else {
            return self.n(Kind::Sym, vec![value], Some(loc));
        };
        let content = r(&node.content_loc());
        let parts = self.literal_parts(node.unescaped(), content, opening.map(|o| self.bytes(o)));
        self.symbol_compose(opening, parts, Some(closing))
    }

    /// The parts of a literal without interpolation: none, one, or one per
    /// line. ref: compiler.rb#visit_symbol_node, #visit_x_string_node
    fn literal_parts(&self, unescaped: &[u8], content: R, opening: Option<&[u8]>) -> Vec<Node> {
        let text = self.bytes(content);
        if text.is_empty() {
            vec![]
        } else if text.contains(&b'\n') {
            self.line_continuations(unescaped, text, content.0, opening)
        } else {
            vec![self.string_internal(unescaped, content)]
        }
    }

    /// ref: compiler.rb#visit_regular_expression_node
    fn regexp_literal(&self, opening: R, content: R, unescaped: &[u8], closing: R) -> Node {
        let delimiters = self.regexp_delimiters(opening, closing);
        let value = regexp_value(self.bytes(content), unescaped, delimiters);
        let parts = self.literal_parts(&value, content, Some(self.bytes(opening)));
        self.regexp_compose(opening, parts, closing)
    }

    /// The opening and closing delimiter of a regexp: `/` and `/`, or the
    /// characters after `%r` and before the options.
    fn regexp_delimiters(&self, opening: R, closing: R) -> (u8, u8) {
        let open = self.bytes(opening).last().copied().unwrap_or(b'/');
        let close = self.bytes(closing).first().copied().unwrap_or(b'/');
        (open, close)
    }

    /// ref: compiler.rb#string_nodes_from_interpolation
    fn interpolation(&mut self, parts: &pm::NodeList<'_>, opening: Option<&[u8]>) -> Vec<Node> {
        self.interpolation_with(parts, opening, None)
    }

    /// `interpolation`; the string parts of a regexp with `delimiters` get
    /// the gem's regexp value.
    fn interpolation_with(
        &mut self,
        parts: &pm::NodeList<'_>,
        opening: Option<&[u8]>,
        delimiters: Option<(u8, u8)>,
    ) -> Vec<Node> {
        let mut out = vec![];
        for part in parts {
            if let Some(s) = part.as_string_node().filter(|s| s.opening_loc().is_none()) {
                let content = r(&s.content_loc());
                let escaped = self.bytes(content);
                let value = match delimiters {
                    Some(d) => regexp_value(escaped, s.unescaped(), d),
                    None => std::borrow::Cow::Borrowed(s.unescaped()),
                };
                if escaped.contains(&b'\n') {
                    out.extend(self.line_continuations(&value, escaped, content.0, opening));
                } else {
                    out.push(self.string_internal(&value, content));
                }
                continue;
            }
            out.extend(self.visit(&part));
        }
        out
    }

    /// ref: compiler.rb#visit_heredoc
    fn heredoc(&mut self, opening: R, parts: &[HeredocPart<'_>], xstr: bool) -> Node {
        let opening_text = self.bytes(opening);
        let mut children: Vec<Node> = vec![];
        let mut indented = false;
        let first_is_string = match parts.first() {
            Some(HeredocPart::Prism(p)) => p.as_string_node().is_some(),
            Some(HeredocPart::Content { .. }) | None => true,
        };
        // The indentation before a leading interpolation; dropped again below.
        if opening_text.starts_with(b"<<~")
            && !first_is_string
            && let Some(HeredocPart::Prism(p)) = parts.first()
        {
            let loc = node_r(p);
            let line = self.line_of(loc.0).saturating_sub(1) as usize;
            let indent = loc.0 - self.line_starts.get(line).copied().unwrap_or(loc.0);
            let range = (loc.0 - indent, loc.1 - indent);
            children.push(self.string_internal(self.bytes(range), range));
            indented = true;
        }
        for part in parts {
            let pushing = match part {
                HeredocPart::Content { loc, unescaped } => {
                    if self.bytes(*loc).contains(&b'\n') {
                        self.line_continuations(
                            unescaped,
                            self.bytes(*loc),
                            loc.0,
                            Some(opening_text),
                        )
                    } else {
                        vec![self.string_internal(unescaped, *loc)]
                    }
                }
                HeredocPart::Prism(p) => match p.as_string_node() {
                    Some(s) if self.bytes(r(&s.content_loc())).contains(&b'\n') => self
                        .line_continuations(
                            s.unescaped(),
                            self.bytes(r(&s.content_loc())),
                            node_r(p).0,
                            Some(opening_text),
                        ),
                    _ => self.visit(p).into_iter().collect(),
                },
            };
            for child in pushing {
                let is_str = child.is(Kind::Str);
                if is_str && child.child_str(0) == Some("") {
                    continue;
                }
                let merge = is_str
                    && children.last().is_some_and(|last| {
                        last.is(Kind::Str) && !last.child_str(0).unwrap_or("").ends_with('\n')
                    });
                if merge {
                    if let Some(last) = children.last_mut() {
                        let text = format!(
                            "{}{}",
                            last.child_str(0).unwrap_or(""),
                            child.child_str(0).unwrap_or("")
                        );
                        let range = join_opt(expr(last), expr(&child));
                        last.children = vec![Child::Str(text)];
                        last.loc = self.loc(range);
                    }
                } else {
                    children.push(child);
                }
            }
        }
        let mut composed = if xstr {
            self.xstring_compose(Some(opening), children, None)
        } else {
            self.string_compose(Some(opening), children, None)
        };
        if indented && !composed.children.is_empty() {
            composed.children.remove(0);
        }
        // The gem's lexer unescapes `\\` even in a heredoc whose identifier
        // is single-quoted, where Ruby keeps both backslashes.
        let identifier = opening_text.get(2..).unwrap_or_default();
        let identifier = identifier
            .strip_prefix(b"~")
            .or_else(|| identifier.strip_prefix(b"-"))
            .unwrap_or(identifier);
        if identifier.starts_with(b"'") {
            unescape_backslashes(&mut composed);
        }
        composed
    }

    /// ref: compiler.rb#string_nodes_from_line_continuations
    fn line_continuations(
        &self,
        unescaped: &[u8],
        escaped: &[u8],
        start: u32,
        opening: Option<&[u8]>,
    ) -> Vec<Node> {
        let mut start = start as usize;
        let unescaped_lines = lines(unescaped);
        let escaped_lines = lines(escaped);
        let percent_array =
            opening.is_some_and(|o| starts_with_any(o, &[b"%w", b"%W", b"%i", b"%I"]));
        let regex =
            opening == Some(b"/".as_slice()) || opening.is_some_and(|o| o.starts_with(b"%r"));
        let to_u32 = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let mut out = vec![];

        if opening
            .is_some_and(|o| o.ends_with(b"'") || starts_with_any(o, &[b"%q", b"%s", b"%w", b"%i"]))
        {
            let mut current_length = 0;
            let mut current_line: Vec<u8> = vec![];
            let last = escaped_lines.len().saturating_sub(1);
            for (index, escaped_line) in escaped_lines.iter().enumerate() {
                let unescaped_line = unescaped_lines.get(index).copied().unwrap_or(b"");
                current_length += escaped_line.len();
                current_line.extend_from_slice(unescaped_line);
                if percent_array && ends_with_backslash_newline(escaped_line) && index != last {
                    continue;
                }
                out.push(self.string_internal(
                    &current_line,
                    (to_u32(start), to_u32(start + current_length)),
                ));
                start += escaped_line.len();
                current_line.clear();
                current_length = 0;
            }
            return out;
        }

        let mut escaped_lengths: Vec<usize> = vec![];
        let mut normalized_lengths: Vec<usize> = vec![];
        let mut do_next_tokens: Vec<bool> = vec![];
        let mut chunks: Vec<Vec<&[u8]>> = vec![];
        for line in &escaped_lines {
            match chunks.last_mut() {
                Some(chunk) if chunk.last().is_some_and(|l| ends_with_continuation(l)) => {
                    chunk.push(line);
                }
                _ => chunks.push(vec![line]),
            }
        }
        for chunk in &chunks {
            let total: usize = chunk.iter().map(|l| l.len()).sum();
            escaped_lengths.push(total);
            let unescaped_lines_count: usize = if regex {
                0
            } else {
                chunk
                    .iter()
                    .map(|line| {
                        let count = count_newline_escapes(line);
                        if ends_with_newline_escape(line) && count > 0 {
                            count - 1
                        } else {
                            count
                        }
                    })
                    .sum()
            };
            let extra = if percent_array { chunk.len() } else { 1 };
            let n = unescaped_lines_count + extra;
            normalized_lengths.extend(std::iter::repeat_n(0, n));
            if let Some(last) = normalized_lengths.last_mut() {
                *last = total;
            }
            do_next_tokens.extend(std::iter::repeat_n(false, n));
            if let Some(last) = do_next_tokens.last_mut() {
                *last = true;
            }
        }
        let mut current_line: Vec<u8> = vec![];
        let mut current_normalized_length = 0;
        let mut emitted_count = 0;
        for (index, unescaped_line) in unescaped_lines.iter().enumerate() {
            current_line.extend_from_slice(unescaped_line);
            current_normalized_length += normalized_lengths.get(index).copied().unwrap_or(0);
            if do_next_tokens.get(index).copied().unwrap_or(false) {
                out.push(self.string_internal(
                    &current_line,
                    (to_u32(start), to_u32(start + current_normalized_length)),
                ));
                start += escaped_lengths.get(emitted_count).copied().unwrap_or(0);
                current_line.clear();
                current_normalized_length = 0;
                emitted_count += 1;
            }
        }
        out
    }
}

/// The `args` of a block, or the count of its numbered parameters.
enum BlockArgs {
    Args(Node),
    Numbered(u8),
}

/// A number literal without a sign of its own.
fn is_unsigned_number(node: &pm::Node<'_>, lowerer: &Lowerer<'_>) -> bool {
    let numeric = node.as_integer_node().is_some()
        || node.as_float_node().is_some()
        || node.as_rational_node().is_some()
        || node.as_imaginary_node().is_some();
    numeric
        && !lowerer.bytes(node_r(node)).starts_with(b"-")
        && !lowerer.bytes(node_r(node)).starts_with(b"+")
}

/// The `inspect` text of `-x` for a number's `inspect` text `x`.
fn negate_literal(value: &str) -> String {
    if let Some(rest) = value.strip_prefix("(0+") {
        format!("(0-{rest}")
    } else if let Some(rest) = value.strip_prefix("(0-") {
        format!("(0+{rest}")
    } else if let Some(rest) = value.strip_prefix("(-") {
        format!("({rest}")
    } else if let Some(rest) = value.strip_prefix('(') {
        format!("(-{rest}")
    } else if let Some(rest) = value.strip_prefix('-') {
        rest.to_string()
    } else {
        format!("-{value}")
    }
}

/// ref: lexer-strings.rb::REGEXP_META_CHARACTERS
const REGEXP_META_CHARACTERS: &[u8] = b"\\$()*+.<>?[]^{|}";

/// The value the gem gives a string part of a regexp literal.
///
/// Prism's unescaped text agrees with the gem's but for control and meta
/// escapes (`\cA`, `\C-a`, `\M-a`): Prism writes them as `\x01`, the gem's
/// lexer as the character itself (ref: lexer-strings.rb#extend_string_escaped).
/// The source is re-read with the gem's rules for regexps; if that does not
/// reproduce Prism's text with the escapes written Prism's way, Prism's text
/// is kept.
fn regexp_value<'a>(
    escaped: &[u8],
    unescaped: &'a [u8],
    delimiters: (u8, u8),
) -> std::borrow::Cow<'a, [u8]> {
    use std::borrow::Cow;
    let has_control = escaped.windows(2).enumerate().any(|(i, w)| {
        w[0] == b'\\'
            && matches!(w[1], b'c' | b'C' | b'M')
            && trailing_backslashes(&escaped[..=i]) % 2 == 1
    });
    if !has_control {
        return Cow::Borrowed(unescaped);
    }
    let mut as_prism: Vec<u8> = Vec::with_capacity(escaped.len());
    let mut as_gem: Vec<u8> = Vec::with_capacity(escaped.len());
    let mut i = 0;
    while i < escaped.len() {
        let c = escaped[i];
        let Some(&d) = escaped.get(i + 1).filter(|_| c == b'\\') else {
            as_prism.push(c);
            as_gem.push(c);
            i += 1;
            continue;
        };
        if d == b'\n' {
            i += 2;
            continue;
        }
        if (d == delimiters.0 || d == delimiters.1) && !REGEXP_META_CHARACTERS.contains(&d) {
            as_prism.push(d);
            as_gem.push(d);
            i += 2;
            continue;
        }
        if d == b'u' {
            let hex = escaped
                .get(i + 2..i + 6)
                .filter(|h| h.iter().all(u8::is_ascii_hexdigit));
            if let Some(ch) = hex
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .and_then(char::from_u32)
            {
                let mut buf = [0; 4];
                let encoded = ch.encode_utf8(&mut buf).as_bytes();
                as_prism.extend_from_slice(encoded);
                as_gem.extend_from_slice(encoded);
                i += 6;
                continue;
            }
        }
        if matches!(d, b'c' | b'C' | b'M') {
            let Some((byte, len)) = control_escape(&escaped[i..]) else {
                return Cow::Borrowed(unescaped);
            };
            as_prism.extend_from_slice(format!("\\x{byte:02X}").as_bytes());
            as_gem.push(byte);
            i += len;
            continue;
        }
        // Any other escape stays as written: the backslash and one character.
        let width = match d {
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            _ => 4,
        };
        let end = (i + 1 + width).min(escaped.len());
        as_prism.extend_from_slice(&escaped[i..end]);
        as_gem.extend_from_slice(&escaped[i..end]);
        i = end;
    }
    if as_prism == unescaped {
        Cow::Owned(as_gem)
    } else {
        Cow::Borrowed(unescaped)
    }
}

/// The byte a `\cX`, `\C-X` or `\M-X` escape at the start of `s` stands for,
/// and the escape's length.
fn control_escape(s: &[u8]) -> Option<(u8, usize)> {
    let (meta, skip) = match (s.get(1)?, s.get(2)) {
        (b'c', _) => (false, 2),
        (b'C', Some(b'-')) => (false, 3),
        (b'M', Some(b'-')) => (true, 3),
        _ => return None,
    };
    let target = *s.get(skip)?;
    let (value, len) = if target == b'\\' {
        let (inner, len) = control_escape(&s[skip..])?;
        (inner, len)
    } else if target == b'?' && !meta {
        return Some((0x7f, skip + 1));
    } else if target < 0x80 {
        (target, 1)
    } else {
        return None;
    };
    let byte = if meta { value | 0x80 } else { value & 0x9f };
    Some((byte, skip + len))
}

/// `\\` to `\` in the values of a `str` and of the `str` parts of a `dstr`.
fn unescape_backslashes(node: &mut Node) {
    if node.is(Kind::Str) {
        if let Some(Child::Str(value)) = node.children.first_mut()
            && value.contains("\\\\")
        {
            *value = value.replace("\\\\", "\\");
        }
        return;
    }
    for child in &mut node.children {
        if let Child::Node(n) = child
            && n.is(Kind::Str)
        {
            unescape_backslashes(n);
        }
    }
}

/// ref: default.rb#collapse_string_parts?
fn collapse_string_parts(parts: &[Node]) -> bool {
    parts.len() == 1 && matches!(parts[0].kind, Kind::Str | Kind::Dstr)
}

/// ref: compiler.rb#multi_target_elements
fn multi_target_elements<'pr>(
    lefts: &pm::NodeList<'pr>,
    rest: Option<pm::Node<'pr>>,
    rights: &pm::NodeList<'pr>,
) -> Vec<pm::Node<'pr>> {
    let mut elements: Vec<pm::Node<'pr>> = lefts.iter().collect();
    if let Some(rest) = rest.filter(|r| r.as_implicit_rest_node().is_none()) {
        elements.push(rest);
    }
    elements.extend(rights.iter());
    elements
}

/// `((a, b))` on the left of an assignment: the gem's grammar builds the
/// inner group, then `begin` (or `multi_lhs` of a node, which splats it) takes
/// its children into the outer one, so one `mlhs` with the outer parentheses
/// remains. The translator only does this for the outermost level.
///
/// ref: ruby33.y `mlhs`, `mlhs_inner`, `mlhs_item`; default.rb#begin
fn collapse_nested_targets(
    mut elements: Vec<pm::Node<'_>>,
    mut no_rest: bool,
) -> Vec<pm::Node<'_>> {
    while let Some(inner) = elements
        .first()
        .and_then(pm::Node::as_multi_target_node)
        .filter(|_| elements.len() == 1 && no_rest)
    {
        no_rest = inner.rest().is_none();
        elements = multi_target_elements(&inner.lefts(), inner.rest(), &inner.rights());
    }
    elements
}

/// ref: default.rb#check_condition
fn check_condition(cond: Node, lowerer: &Lowerer<'_>) -> Node {
    match cond.kind {
        Kind::Begin if cond.children.len() == 1 => {
            let mut cond = cond;
            if let Some(Child::Node(inner)) = cond.children.pop() {
                cond.children
                    .push(Child::Node(check_condition(inner, lowerer)));
            }
            cond
        }
        Kind::And | Kind::Or => {
            let mut cond = cond;
            cond.children = cond
                .children
                .into_iter()
                .map(|c| match c {
                    Child::Node(n) => Child::Node(check_condition(n, lowerer)),
                    other => other,
                })
                .collect();
            cond
        }
        Kind::Irange | Kind::Erange => {
            let mut cond = cond;
            cond.kind = if cond.kind == Kind::Irange {
                Kind::Iflipflop
            } else {
                Kind::Eflipflop
            };
            cond.children = cond
                .children
                .into_iter()
                .map(|c| match c {
                    Child::Node(n) => Child::Node(check_condition(n, lowerer)),
                    other => other,
                })
                .collect();
            cond
        }
        Kind::Regexp => {
            let range = expr(&cond);
            lowerer.n(Kind::MatchCurrentLine, vec![Child::Node(cond)], range)
        }
        _ => cond,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_print_as_ruby_inspects_them() {
        // ref: `p [1e14, 1e15, ...]` in Ruby 4.0
        let cases = [
            (1e14, "100000000000000.0"),
            (1e15, "1.0e+15"),
            (123_456_789_012_345.0, "123456789012345.0"),
            (1_234_567_890_123_456.0, "1.234567890123456e+15"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e-4, "0.0001"),
            (1e-5, "1.0e-05"),
            (5e-324, "5.0e-324"),
            (1.797_693_134_862_315_7e308, "1.7976931348623157e+308"),
            (100.0, "100.0"),
            (2.5e-5, "2.5e-05"),
            (-0.0, "-0.0"),
            (0.1, "0.1"),
            (1.5e300, "1.5e+300"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (value, text) in cases {
            assert_eq!(ruby_float(value), text, "{value:e}");
        }
    }

    #[test]
    fn integers_of_any_size_print_in_decimal() {
        assert_eq!(decimal(&[]), "0");
        assert_eq!(decimal(&[42]), "42");
        assert_eq!(decimal(&[0, 0, 1]), "18446744073709551616");
        assert_eq!(decimal(&[12345, 0, 0, 1]), "79228162514264337593543962681");
    }

    #[test]
    fn negating_a_literal_flips_its_inspect_text() {
        assert_eq!(negate_literal("1"), "-1");
        assert_eq!(negate_literal("-1.5"), "1.5");
        assert_eq!(negate_literal("(2/1)"), "(-2/1)");
        assert_eq!(negate_literal("(0+3i)"), "(0-3i)");
        assert_eq!(negate_literal("(0+(3/2)*i)"), "(0-(3/2)*i)");
    }

    #[test]
    fn control_escapes_in_a_regexp_become_characters() {
        let value = |src: &str, prism: &str| {
            String::from_utf8(
                regexp_value(src.as_bytes(), prism.as_bytes(), (b'/', b'/')).into_owned(),
            )
            .unwrap()
        };
        assert_eq!(value(r"\cA\C-b\c?", r"\x01\x02\x7F"), "\u{1}\u{2}\u{7f}");
        // A `\x01` the source spells out stays as written.
        assert_eq!(value(r"\x01\cA", r"\x01\x01"), "\\x01\u{1}");
        assert_eq!(value(r"a\/b\cA", r"a/b\x01"), "a/b\u{1}");
        // No control escape: Prism's text as it is.
        assert_eq!(value(r"\x41\s", r"\x41\s"), r"\x41\s");
        // Prism's text is not what the gem's rules predict: keep Prism's.
        assert_eq!(value(r"\cA", "unexpected"), "unexpected");
    }
}
