# AGENTS.md

You must use ASD-STE100 Simplified Technical English (STE) when it doesn't detract from meaning.

## What this is

`reek-rs` is a Rust port of the CLI of the Ruby gem
[`reek`](https://github.com/troessner/reek), a code smell detector for Ruby.
Single crate, one binary (`reek-rs`) plus a library (`reek_rs`).

Only the CLI is ported. The gem's Ruby API (`Reek::Examiner`, the report
classes), its RSpec matchers, its Rake task and custom detectors written in
Ruby are deliberately dropped — see `docs/design-notes.md`.

**The gem is the reference implementation, but parity is not 1:1.** Behaviour
that differs from it is a bug *unless* it is written up in
[`docs/accepted-diffs.md`](docs/accepted-diffs.md). Read that file and
[`docs/design-notes.md`](docs/design-notes.md) before changing anything
non-trivial. If you introduce a new difference, add an entry in the same change.

The gem is not vendored. Differential work needs a local checkout of it (the
scripts default to `../../ruby/reek`, override with `REEK_GEM_DIR`), with
`bundle install` done there.

## Toolchain

The pinned toolchain is in `rust-toolchain.toml`. If your shell's `cargo` comes
from a version manager that pins an older Rust (`RUSTUP_TOOLCHAIN` set by mise,
for example), run cargo through rustup's proxy:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
```

## Layout

| Path | What |
|---|---|
| `src/ast/node.rs` | the owned AST in the parser gem's shape (design decision 1) |
| `src/ast/kind.rs` | one `Kind` per parser-gem node type |
| `src/ast/ext.rs` | the gem's sexp extensions: per-type helpers on a node |
| `src/ast/lower.rs` | Prism's tree → the gem-shaped AST (a port of Prism's own `Translation::Parser`) |
| `src/ast/comments.rs` | comment association (the parser gem's `Comment::Associator`, by identity) |
| `src/source.rs` | parse one source: CRLF, Prism (with a Ruby 3.3 fallback), lower, associate comments |
| `src/context/` | the context tree and the context builder (decision 2) |
| `src/detectors/` | one module per detector; `mod.rs` is `BaseDetector` (decision 3) |
| `src/code_comment.rs` | `# :reek:Smell { options }` directives |
| `src/config/` | `.reek.yml`: YAML reader, schema, converter, file finder, directives, excluded paths |
| `src/examiner.rs` | one source → its sorted, de-duplicated warnings |
| `src/smell_warning.rs` | a warning, its ordering and the gem's hash layout; documentation links |
| `src/errors.rs` | `ReekError`: the gem's per-source errors and their long messages |
| `src/lib.rs` | the library root; the panic-family lints for shipped code |
| `src/report/` | text, JSON, YAML (hand-written Psych-style emitter), XML, GitHub and HTML |
| `src/cli/` | in the binary's module tree: clap options, the source locator, parallel examination, the report and todo commands |
| `src/main.rs` | the entry point |
| `examples/dump_ast.rs`, `examples/smells.rs` | the Rust side of the two differential harnesses |
| `scripts/dump_ast.rb`, `scripts/ast_diff.rb` | AST parity: the gem's tree vs the lowering, over any corpus |
| `scripts/smells.rb`, `scripts/diff_smells.rb` | warning parity: the gem's `Examiner` vs `reek-rs`, per smell type |
| `scripts/regen_ast_golden.sh` | regenerates `tests/ast_golden/*.sexp` from the gem |
| `scripts/bench.sh` | hyperfine, the gem vs `reek-rs`; rewrites the README table |
| `tests/` | CLI integration tests; `ast_golden/` holds the gem's AST dumps, `fixtures/` the gem's report output |
| `docs/` | design notes and accepted diffs |

Unit tests live in `#[cfg(test)] mod tests` next to the code; CLI-level tests
live in `tests/`.

## Workflow — do it in this order

1. **Write the failing test first.** Run it and *read the failure* — a test that
   passes immediately, or fails with the wrong message, is not yet a test of the
   thing you meant.
2. **Then write the implementation**, and only enough of it to make that test
   pass.
3. **Check your work.** Run the full suite, not just the new test. If the change
   touches the lowering, run `scripts/ast_diff.rb` over a corpus; if it touches
   detection, run `scripts/diff_smells.rb` (both need
   `cargo build --release --example dump_ast` / `--example smells` first). A
   change is not done while either reports a difference that is not in
   `docs/accepted-diffs.md`.
4. **Run the linters last**, and get them clean before you call the work done.

```bash
cargo test --quiet                           # full suite; show details only on failure
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items
cargo fmt
```

Do not report a change as finished until every one of them is green. If
something is left failing or unfinished, say so explicitly rather than
narrowing the scope quietly.

## Where tests go

- A lowering case → `tests/ast_golden/` (a `.rb` snippet and the gem's `.sexp`
  dump, made by `scripts/dump_ast.rb`), checked by `tests/ast_parity.rs`.
- A detector behaviour → a unit test in that detector's module, through
  `detectors::test_support`.
- Anything mirroring a gem spec → port the gem's example and keep a
  `ref: spec/<file>.rb:<line>` comment.
- A CLI flag, an exit code, an end-to-end report → `tests/`.

## Conventions

- Comments cite the gem: `ref: lib/reek/<file>.rb#method`. Keep that habit — it
  is how a reader checks parity. A Rust function that ports a Ruby method keeps
  its name, minus the `?`.
- Detectors read the gem-shaped AST only, never Prism nodes. A Ruby construct
  the gem's parser represents differently from Prism is the lowering's problem.
- **Parallelism must not change output.** Sources are examined in parallel;
  results are reported in the order the source locator found the files.
- Exit codes: **0** no smells, **2** smells found (the gem's defaults, both
  configurable), **1** the tool itself failed.
- Write in-code comments that describe why code does what it does, not what it
  does. Be concise and direct.
