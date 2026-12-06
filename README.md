# reek-rs

[![CI](https://github.com/rwojsznis/reek-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rwojsznis/reek-rs/actions/workflows/ci.yml?query=branch%3Amain)
[![codecov](https://codecov.io/gh/rwojsznis/reek-rs/graph/badge.svg)](https://codecov.io/gh/rwojsznis/reek-rs)

> [!NOTE]
> A Rust port of the [reek](https://github.com/troessner/reek) gem's command-line tool: the same code smell detectors for Ruby, as a single binary, with no Ruby needed. Made for git hooks and CI.

## Speed

<!-- bench:start -->
| Source tree | reek | reek-rs | Speed-up |
|---|---|---|---|
| `reek/lib` (134 files) | 1.01 s | **59 ms** | 17× |
| `activerecord-8.1.4/lib` (397 files) | 12.22 s | **316 ms** | 39× |
| `rubocop-1.93.0/lib` (960 files) | 12.38 s | **520 ms** | 24× |

(mean of [hyperfine](https://github.com/sharkdp/hyperfine) runs, `-f json`, no configuration; Mac Studio M1 Max, reek 6.6.0, Ruby 4.0.7, Rust 1.100.1)
<!-- bench:end -->

Regenerate with `scripts/bench.sh DIR...`.

## What works

- All 29 of reek's smell detectors, with the same defaults.
- `.reek.yml`, unchanged: `detectors`, `directories` and `exclude_paths`.
- `# :reek:SmellName { options }` source comments, unchanged.
- The same flags: `--format text|json|yaml|xml|github|html`, `--smell`, `--todo`,
  `--stdin-filename`, `--sort-by`, `--force-exclusion`, the exit-code options, and the rest
  (`reek-rs --help`).
- Sources are parsed with [Prism](https://github.com/ruby/prism), so current Ruby syntax is
  understood.

## What was left out

Everything that is a Ruby API rather than the CLI:

- the programmatic API (`Reek::Examiner`, the report classes),
- the RSpec matchers (`reek_of` and friends),
- the Rake task,
- custom detectors written in Ruby.

`reek-rs` does not aim to match the gem byte for byte. Every known difference is listed in
[`docs/accepted-diffs.md`](docs/accepted-diffs.md); anything else is a bug.

## How close is it?

Checked against the gem (reek 6.6.0) with its default configuration over every Ruby file of
571 installed gems plus reek's own repository — 38,600 files, about 400,000 warnings:

- 28 of the 29 detectors find exactly the same warnings (type, context, lines, message,
  parameters).
- `IrresponsibleModule` finds 218 more (of 35,396), all in generated code with many identical
  classes, because the gem lets identical classes share comments (accepted diff 1).
- The AST the detectors read matches the gem's parser output, lines, byte ranges and comment
  association included, on ~100,000 files.
- On a production Rails app (~6,700 Ruby files) with its own `.reek.yml`, the text, JSON, YAML,
  XML and GitHub reports are byte-identical to the gem's — in 1.1 s instead of 33 s. With every
  detector enabled, all ~8,800 warnings match.

The harnesses are in `scripts/` (`diff_smells.rb`, `ast_diff.rb`).

## How it works

Prism parses each file, and the tree is converted into the AST shape reek's detectors were
written against (the `parser` gem's), so every detector ports line for line. Files are
examined in parallel. See [`docs/design-notes.md`](docs/design-notes.md).

## Install

Download a binary from the [releases page](https://github.com/rwojsznis/reek-rs/releases),
or build it with `cargo build --release`.

## License

MIT, like reek. See [`LICENSE.txt`](LICENSE.txt).
