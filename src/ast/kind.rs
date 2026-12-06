//! The node kinds of the parser gem's AST, one variant per type symbol.
//!
//! Generated from `Parser::Meta::NODE_TYPES` (parser 3.3). The lowering in
//! `ast::lower` only emits a subset; the rest exist so that the s-expression
//! dump in `tests/ast_parity.rs` can name every type the gem can produce.

/// A parser-gem node type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// `__ENCODING__`
    KwEncoding,
    /// `__FILE__`
    KwFile,
    /// `__LINE__`
    KwLine,
    /// `alias`
    Alias,
    /// `and`
    And,
    /// `and_asgn`
    AndAsgn,
    /// `arg`
    Arg,
    /// `arg_expr`
    ArgExpr,
    /// `args`
    Args,
    /// `array`
    Array,
    /// `array_pattern`
    ArrayPattern,
    /// `array_pattern_with_tail`
    ArrayPatternWithTail,
    /// `back_ref`
    BackRef,
    /// `begin`
    Begin,
    /// `block`
    Block,
    /// `block_pass`
    BlockPass,
    /// `blockarg`
    Blockarg,
    /// `blockarg_expr`
    BlockargExpr,
    /// `blocknilarg`
    Blocknilarg,
    /// `break`
    Break,
    /// `case`
    Case,
    /// `case_match`
    CaseMatch,
    /// `casgn`
    Casgn,
    /// `cbase`
    Cbase,
    /// `class`
    Class,
    /// `complex`
    Complex,
    /// `const`
    Const,
    /// `const_pattern`
    ConstPattern,
    /// `csend`
    Csend,
    /// `cvar`
    Cvar,
    /// `cvasgn`
    Cvasgn,
    /// `def`
    Def,
    /// `defined?`
    Defined,
    /// `defs`
    Defs,
    /// `dstr`
    Dstr,
    /// `empty`: not a parser type. The gem builds `AST::Node.new(:empty)` for
    /// a source with no code (source_code.rb#parse), and so does the lowering.
    Empty,
    /// `dsym`
    Dsym,
    /// `eflipflop`
    Eflipflop,
    /// `empty_else`
    EmptyElse,
    /// `ensure`
    Ensure,
    /// `erange`
    Erange,
    /// `false`
    False,
    /// `find_pattern`
    FindPattern,
    /// `float`
    Float,
    /// `for`
    For,
    /// `forward_arg`
    ForwardArg,
    /// `forward_args`
    ForwardArgs,
    /// `forwarded_args`
    ForwardedArgs,
    /// `forwarded_kwrestarg`
    ForwardedKwrestarg,
    /// `forwarded_restarg`
    ForwardedRestarg,
    /// `gvar`
    Gvar,
    /// `gvasgn`
    Gvasgn,
    /// `hash`
    Hash,
    /// `hash_pattern`
    HashPattern,
    /// `ident`
    Ident,
    /// `if`
    If,
    /// `if_guard`
    IfGuard,
    /// `iflipflop`
    Iflipflop,
    /// `in_match`
    InMatch,
    /// `in_pattern`
    InPattern,
    /// `index`
    Index,
    /// `indexasgn`
    Indexasgn,
    /// `int`
    Int,
    /// `irange`
    Irange,
    /// `itarg`
    Itarg,
    /// `itblock`
    Itblock,
    /// `ivar`
    Ivar,
    /// `ivasgn`
    Ivasgn,
    /// `kwarg`
    Kwarg,
    /// `kwargs`
    Kwargs,
    /// `kwbegin`
    Kwbegin,
    /// `kwnilarg`
    Kwnilarg,
    /// `kwoptarg`
    Kwoptarg,
    /// `kwrestarg`
    Kwrestarg,
    /// `kwsplat`
    Kwsplat,
    /// `lambda`
    Lambda,
    /// `lvar`
    Lvar,
    /// `lvasgn`
    Lvasgn,
    /// `masgn`
    Masgn,
    /// `match_alt`
    MatchAlt,
    /// `match_as`
    MatchAs,
    /// `match_current_line`
    MatchCurrentLine,
    /// `match_nil_pattern`
    MatchNilPattern,
    /// `match_pattern`
    MatchPattern,
    /// `match_pattern_p`
    MatchPatternP,
    /// `match_rest`
    MatchRest,
    /// `match_var`
    MatchVar,
    /// `match_with_lvasgn`
    MatchWithLvasgn,
    /// `match_with_trailing_comma`
    MatchWithTrailingComma,
    /// `mlhs`
    Mlhs,
    /// `module`
    Module,
    /// `next`
    Next,
    /// `nil`
    Nil,
    /// `not`
    Not,
    /// `nth_ref`
    NthRef,
    /// `numargs`
    Numargs,
    /// `numblock`
    Numblock,
    /// `objc_kwarg`
    ObjcKwarg,
    /// `objc_restarg`
    ObjcRestarg,
    /// `objc_varargs`
    ObjcVarargs,
    /// `op_asgn`
    OpAsgn,
    /// `optarg`
    Optarg,
    /// `or`
    Or,
    /// `or_asgn`
    OrAsgn,
    /// `pair`
    Pair,
    /// `pin`
    Pin,
    /// `postexe`
    Postexe,
    /// `preexe`
    Preexe,
    /// `procarg0`
    Procarg0,
    /// `rational`
    Rational,
    /// `redo`
    Redo,
    /// `regexp`
    Regexp,
    /// `regopt`
    Regopt,
    /// `resbody`
    Resbody,
    /// `rescue`
    Rescue,
    /// `restarg`
    Restarg,
    /// `restarg_expr`
    RestargExpr,
    /// `retry`
    Retry,
    /// `return`
    Return,
    /// `sclass`
    Sclass,
    /// `self`
    SelfRef,
    /// `send`
    Send,
    /// `shadowarg`
    Shadowarg,
    /// `splat`
    Splat,
    /// `str`
    Str,
    /// `super`
    Super,
    /// `sym`
    Sym,
    /// `true`
    True,
    /// `undef`
    Undef,
    /// `unless_guard`
    UnlessGuard,
    /// `until`
    Until,
    /// `until_post`
    UntilPost,
    /// `when`
    When,
    /// `while`
    While,
    /// `while_post`
    WhilePost,
    /// `xstr`
    Xstr,
    /// `yield`
    Yield,
    /// `zsuper`
    Zsuper,
}

impl Kind {
    /// Every kind, in the order of the gem's type names.
    pub const ALL: &[Kind] = &[
        Kind::KwEncoding,
        Kind::KwFile,
        Kind::KwLine,
        Kind::Alias,
        Kind::And,
        Kind::AndAsgn,
        Kind::Arg,
        Kind::ArgExpr,
        Kind::Args,
        Kind::Array,
        Kind::ArrayPattern,
        Kind::ArrayPatternWithTail,
        Kind::BackRef,
        Kind::Begin,
        Kind::Block,
        Kind::BlockPass,
        Kind::Blockarg,
        Kind::BlockargExpr,
        Kind::Blocknilarg,
        Kind::Break,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Casgn,
        Kind::Cbase,
        Kind::Class,
        Kind::Complex,
        Kind::Const,
        Kind::ConstPattern,
        Kind::Csend,
        Kind::Cvar,
        Kind::Cvasgn,
        Kind::Def,
        Kind::Defined,
        Kind::Defs,
        Kind::Dstr,
        Kind::Empty,
        Kind::Dsym,
        Kind::Eflipflop,
        Kind::EmptyElse,
        Kind::Ensure,
        Kind::Erange,
        Kind::False,
        Kind::FindPattern,
        Kind::Float,
        Kind::For,
        Kind::ForwardArg,
        Kind::ForwardArgs,
        Kind::ForwardedArgs,
        Kind::ForwardedKwrestarg,
        Kind::ForwardedRestarg,
        Kind::Gvar,
        Kind::Gvasgn,
        Kind::Hash,
        Kind::HashPattern,
        Kind::Ident,
        Kind::If,
        Kind::IfGuard,
        Kind::Iflipflop,
        Kind::InMatch,
        Kind::InPattern,
        Kind::Index,
        Kind::Indexasgn,
        Kind::Int,
        Kind::Irange,
        Kind::Itarg,
        Kind::Itblock,
        Kind::Ivar,
        Kind::Ivasgn,
        Kind::Kwarg,
        Kind::Kwargs,
        Kind::Kwbegin,
        Kind::Kwnilarg,
        Kind::Kwoptarg,
        Kind::Kwrestarg,
        Kind::Kwsplat,
        Kind::Lambda,
        Kind::Lvar,
        Kind::Lvasgn,
        Kind::Masgn,
        Kind::MatchAlt,
        Kind::MatchAs,
        Kind::MatchCurrentLine,
        Kind::MatchNilPattern,
        Kind::MatchPattern,
        Kind::MatchPatternP,
        Kind::MatchRest,
        Kind::MatchVar,
        Kind::MatchWithLvasgn,
        Kind::MatchWithTrailingComma,
        Kind::Mlhs,
        Kind::Module,
        Kind::Next,
        Kind::Nil,
        Kind::Not,
        Kind::NthRef,
        Kind::Numargs,
        Kind::Numblock,
        Kind::ObjcKwarg,
        Kind::ObjcRestarg,
        Kind::ObjcVarargs,
        Kind::OpAsgn,
        Kind::Optarg,
        Kind::Or,
        Kind::OrAsgn,
        Kind::Pair,
        Kind::Pin,
        Kind::Postexe,
        Kind::Preexe,
        Kind::Procarg0,
        Kind::Rational,
        Kind::Redo,
        Kind::Regexp,
        Kind::Regopt,
        Kind::Resbody,
        Kind::Rescue,
        Kind::Restarg,
        Kind::RestargExpr,
        Kind::Retry,
        Kind::Return,
        Kind::Sclass,
        Kind::SelfRef,
        Kind::Send,
        Kind::Shadowarg,
        Kind::Splat,
        Kind::Str,
        Kind::Super,
        Kind::Sym,
        Kind::True,
        Kind::Undef,
        Kind::UnlessGuard,
        Kind::Until,
        Kind::UntilPost,
        Kind::When,
        Kind::While,
        Kind::WhilePost,
        Kind::Xstr,
        Kind::Yield,
        Kind::Zsuper,
    ];

    /// The gem's type symbol, without the colon.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::KwEncoding => "__ENCODING__",
            Kind::KwFile => "__FILE__",
            Kind::KwLine => "__LINE__",
            Kind::Alias => "alias",
            Kind::And => "and",
            Kind::AndAsgn => "and_asgn",
            Kind::Arg => "arg",
            Kind::ArgExpr => "arg_expr",
            Kind::Args => "args",
            Kind::Array => "array",
            Kind::ArrayPattern => "array_pattern",
            Kind::ArrayPatternWithTail => "array_pattern_with_tail",
            Kind::BackRef => "back_ref",
            Kind::Begin => "begin",
            Kind::Block => "block",
            Kind::BlockPass => "block_pass",
            Kind::Blockarg => "blockarg",
            Kind::BlockargExpr => "blockarg_expr",
            Kind::Blocknilarg => "blocknilarg",
            Kind::Break => "break",
            Kind::Case => "case",
            Kind::CaseMatch => "case_match",
            Kind::Casgn => "casgn",
            Kind::Cbase => "cbase",
            Kind::Class => "class",
            Kind::Complex => "complex",
            Kind::Const => "const",
            Kind::ConstPattern => "const_pattern",
            Kind::Csend => "csend",
            Kind::Cvar => "cvar",
            Kind::Cvasgn => "cvasgn",
            Kind::Def => "def",
            Kind::Defined => "defined?",
            Kind::Defs => "defs",
            Kind::Dstr => "dstr",
            Kind::Empty => "empty",
            Kind::Dsym => "dsym",
            Kind::Eflipflop => "eflipflop",
            Kind::EmptyElse => "empty_else",
            Kind::Ensure => "ensure",
            Kind::Erange => "erange",
            Kind::False => "false",
            Kind::FindPattern => "find_pattern",
            Kind::Float => "float",
            Kind::For => "for",
            Kind::ForwardArg => "forward_arg",
            Kind::ForwardArgs => "forward_args",
            Kind::ForwardedArgs => "forwarded_args",
            Kind::ForwardedKwrestarg => "forwarded_kwrestarg",
            Kind::ForwardedRestarg => "forwarded_restarg",
            Kind::Gvar => "gvar",
            Kind::Gvasgn => "gvasgn",
            Kind::Hash => "hash",
            Kind::HashPattern => "hash_pattern",
            Kind::Ident => "ident",
            Kind::If => "if",
            Kind::IfGuard => "if_guard",
            Kind::Iflipflop => "iflipflop",
            Kind::InMatch => "in_match",
            Kind::InPattern => "in_pattern",
            Kind::Index => "index",
            Kind::Indexasgn => "indexasgn",
            Kind::Int => "int",
            Kind::Irange => "irange",
            Kind::Itarg => "itarg",
            Kind::Itblock => "itblock",
            Kind::Ivar => "ivar",
            Kind::Ivasgn => "ivasgn",
            Kind::Kwarg => "kwarg",
            Kind::Kwargs => "kwargs",
            Kind::Kwbegin => "kwbegin",
            Kind::Kwnilarg => "kwnilarg",
            Kind::Kwoptarg => "kwoptarg",
            Kind::Kwrestarg => "kwrestarg",
            Kind::Kwsplat => "kwsplat",
            Kind::Lambda => "lambda",
            Kind::Lvar => "lvar",
            Kind::Lvasgn => "lvasgn",
            Kind::Masgn => "masgn",
            Kind::MatchAlt => "match_alt",
            Kind::MatchAs => "match_as",
            Kind::MatchCurrentLine => "match_current_line",
            Kind::MatchNilPattern => "match_nil_pattern",
            Kind::MatchPattern => "match_pattern",
            Kind::MatchPatternP => "match_pattern_p",
            Kind::MatchRest => "match_rest",
            Kind::MatchVar => "match_var",
            Kind::MatchWithLvasgn => "match_with_lvasgn",
            Kind::MatchWithTrailingComma => "match_with_trailing_comma",
            Kind::Mlhs => "mlhs",
            Kind::Module => "module",
            Kind::Next => "next",
            Kind::Nil => "nil",
            Kind::Not => "not",
            Kind::NthRef => "nth_ref",
            Kind::Numargs => "numargs",
            Kind::Numblock => "numblock",
            Kind::ObjcKwarg => "objc_kwarg",
            Kind::ObjcRestarg => "objc_restarg",
            Kind::ObjcVarargs => "objc_varargs",
            Kind::OpAsgn => "op_asgn",
            Kind::Optarg => "optarg",
            Kind::Or => "or",
            Kind::OrAsgn => "or_asgn",
            Kind::Pair => "pair",
            Kind::Pin => "pin",
            Kind::Postexe => "postexe",
            Kind::Preexe => "preexe",
            Kind::Procarg0 => "procarg0",
            Kind::Rational => "rational",
            Kind::Redo => "redo",
            Kind::Regexp => "regexp",
            Kind::Regopt => "regopt",
            Kind::Resbody => "resbody",
            Kind::Rescue => "rescue",
            Kind::Restarg => "restarg",
            Kind::RestargExpr => "restarg_expr",
            Kind::Retry => "retry",
            Kind::Return => "return",
            Kind::Sclass => "sclass",
            Kind::SelfRef => "self",
            Kind::Send => "send",
            Kind::Shadowarg => "shadowarg",
            Kind::Splat => "splat",
            Kind::Str => "str",
            Kind::Super => "super",
            Kind::Sym => "sym",
            Kind::True => "true",
            Kind::Undef => "undef",
            Kind::UnlessGuard => "unless_guard",
            Kind::Until => "until",
            Kind::UntilPost => "until_post",
            Kind::When => "when",
            Kind::While => "while",
            Kind::WhilePost => "while_post",
            Kind::Xstr => "xstr",
            Kind::Yield => "yield",
            Kind::Zsuper => "zsuper",
        }
    }

    /// The kind for a gem type name, if the gem has one.
    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.as_str() == name)
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
