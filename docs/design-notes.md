# Design notes

How `reek-rs` is put together, and what it leaves out. Source comments cite the
decisions by number ("design decision 1").

## Scope

The port is the gem's **command-line tool**: the same detectors, the same
`.reek.yml` format, the same `# :reek:` source comments, the same report
formats and the same flags. A project's existing configuration and comments
work unchanged.

Dropped, because they are Ruby APIs and a binary cannot offer them:

- `Reek::Examiner`, `Reek::Report::*` and the rest of the programmatic API
  (`docs/API.md` in the gem).
- The RSpec matchers (`reek`, `reek_of`, `reek_only_of`).
- The Rake task (`Reek::Rake::Task`).
- Custom detectors written in Ruby (subclasses of `BaseDetector`, picked up by
  `BaseDetector.descendants`).
- The Code Climate engine output (`lib/reek/code_climate/`). The CLI never
  exposed it.

Parity is not 1:1. Where the gem's behaviour falls out of the parser gem's
quirks, or of Ruby semantics a Rust binary would have to emulate byte for byte,
the port may differ; every such difference is in `docs/accepted-diffs.md`.

## Decision 1 — Prism parses, the AST keeps the parser gem's shape

The gem's detectors are written against the whitequark `parser` gem's AST:
`(send nil :puts (str "x"))`, `:csend`, `:op_asgn`, `:lvasgn`, and the sexp
extension modules (`lib/reek/ast/sexp_extensions/`) mixed into nodes by type.
Prism's tree is shaped differently (one `CallNode` for `send` and `csend`, a
family of `*OperatorWriteNode`s for `op_asgn`, and so on).

`ast::lower` converts Prism's tree into an owned `ast::Node` tree that uses the
parser gem's node types and child layout. Everything downstream — the context
builder, all 29 detectors — then ports line for line from the gem, and a
reviewer can check a Rust function against the Ruby method its `ref:` comment
names.

The owned tree also gives what the detectors need and Prism's Rust bindings do
not: structural equality and hashing (`DuplicateMethodCall` and
`RepeatedConditional` group calls by it), generic child iteration, and no
lifetime tied to the parser.

The lowering targets the gem's AST as reek builds it today: parser 3.3 with
`emit_lambda = true` and every other `emit_*` flag at its legacy default. So a
single block parameter is `(args (arg :x))`, not `procarg0`; keyword arguments
are a `hash`, not `kwargs`; `a[1]` is a `send` of `:[]`, not `index`.
`tests/ast_parity.rs` checks the lowering against dumps the gem made
(`scripts/dump_ast.rb`).

Comments are associated with nodes by a port of the parser gem's
`Comment::Associator` (`ast::comments`), keyed by node identity rather than by
structural equality — see accepted diffs.

## Decision 2 — the context tree is an arena

The gem's contexts are a class hierarchy (`ModuleContext`, `GhostContext`,
`MethodContext`, …) with mutable parent links. `context::ContextTree` is a
`Vec<Context>` indexed by `CtxId`; `ContextKind` stands in for the class, and a
`match` on it stands in for each overridden method. The builder keeps the gem's
quirks on purpose: a `class << self` context is linked to its parent but not
appended to it, and forwards statements and `self` references there.

## Decision 3 — a detector is a static value

Each detector is a `static DETECTOR: Detector` with its smell type, context
types, extra defaults and a `sniff` function. `detectors::ALL` lists them in
the gem's order. `detectors::run` is `BaseDetector#run`: it merges the defaults
with the `.reek.yml` directive and the source comments, checks `enabled` and
`exclude`, and calls `sniff` with a `Sniff` (the gem's detector instance).

## Decision 4 — sources are examined in parallel

Each source is independent, so the CLI examines them on a rayon pool. Reports
still list sources in the order the source locator found them.

## Documentation links

Warnings link to the gem's documentation for each smell, pinned to the gem
release the port follows (`smell_warning::REEK_DOCS_VERSION`).
