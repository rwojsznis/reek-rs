# Accepted differences from the gem

Every place `reek-rs` behaves differently from the Ruby gem, with the reason.
The gem is the reference implementation, so anything not listed here is a bug.

---

## 1. Comments are associated by node identity

**Gem.** `Parser::Source::Comment.associate` keys its map by structural
equality, so two identical nodes (two `def foo; end` in different classes)
share one comment list, and a `:reek:` comment on one applies to both.

**Port.** Each node carries the comments the associator gave that node only.

The merged list also feeds `IrresponsibleModule`: in the gem, a class
structurally equal to an earlier one gets that class's comments (trailing ones
too) as leading comments, so it may count as descriptively commented. The port
reports it. Example: two `class Bravo; x; end` in one module, the first ending
with `# trailing words here` — the gem reports only the first. Over the 38k
files of the installed-gems corpus and reek's own repository this is 218 more
`IrresponsibleModule` warnings (of 35,396), all in generated code with many
identical classes;
patching the gem to associate by identity makes the two agree exactly.

## 2. Configuration patterns use Rust regex syntax

**Gem.** `/.../` strings in `.reek.yml` and `!ruby/regexp` in comments are Ruby
(Onigmo) regexps.

**Port.** They are compiled with the `regex` crate, which has no look-around,
no backreferences and no `\h`. A pattern it rejects is a configuration error.

The same holds for `directories:` keys, which the gem turns into regexps with
`glob_to_regexp`: a key the `regex` crate rejects is an error when the
configuration loads (the gem fails later, while examining). In a
`!ruby/regexp /.../flags` comment option, `i`, `m` and `x` become `(?i)`,
`(?s)` and `(?x)`; `n` is dropped; a pattern that does not compile makes the
comment "cannot parse".

## 3. `.reek.yml` values are used as validated

**Gem.** dry-schema validates the *coerced* values but the detectors then read
the raw ones. So `enabled: "false"` and `enabled: 0` pass validation and leave
the detector **enabled** (both are truthy in Ruby), and `max_statements: "8"`
or `exclude: ""` pass validation and then crash the detector.

**Port.** The coerced values are the ones used: `false`, `8`, `[]`. The
configuration means what it says.

## 4. Configuration error wording

The framing ("Invalid configuration file ...", "Error: ...") is the gem's; the
detail differs where it comes from a library rather than from reek:

- YAML syntax errors use saphyr's wording: `(path): … at line L column C`.
- YAML aliases are rejected: "YAML aliases are not supported (line N)".
- I/O errors read "No such file or directory - path" (Ruby adds "@ rb_sysopen").
- A top-level value that is not a mapping is always "unrecognized configuration data".
- `directories:` set to a scalar is "[/directories] must be a hash." (the gem
  leaks a `NoMethodError`).
- NaN or Infinity for an integer option is "must be an integer".
- A directory name containing "." is shown as written; dry-schema prints the
  dot as "/".

## 5. YAML is read as plain YAML

- A plain `:name` scalar is the string `name`. The gem's Psych reads a Symbol:
  `- :foo` in a string list is a schema error there, and `:detectors:` is
  silently ignored.
- Mapping keys are strings, so a non-string directory key is accepted (the gem
  crashes).
- Integers beyond 64 bits become floats.
- Tags on collections and the `<<` merge key get no special treatment.
- libyaml and saphyr accept slightly different syntax at the edges (e.g.
  `[:foo]`).

## 6. Source-comment options Psych would refuse

A Symbol, a Date/Time, an alias or a bad `!ruby/regexp` in `# :reek:Smell { … }`
is reported as unparseable options (a non-string key as a bad key). The gem
reports these as an `IncomprehensibleSourceError` for the whole file.

## 7. Long error messages

The gem's long error messages (syntax errors, bad source comments) come from
`<<-` heredocs and keep 8 spaces of indentation on every line. The port prints
the same text without it. Also:

- No "Original backtrace" / "Original exception" section: there is no Ruby
  backtrace to show.
- The exception text is Prism's or Rust's message, not Ruby's
  `#<Parser::SyntaxError: …>` inspect output.
- The encoding error drops the gem's link to an article on fixing encodings.
- The "cannot be processed by Reek" error for a source that could not be
  examined asks for a reek-rs bug report instead of pointing at reek's
  issue tracker.

## 8. `exclude_paths` on case-insensitive file systems

A literal path segment in `exclude_paths` keeps the spelling written in the
configuration; Ruby's `Dir[]` uses the name on disk. On macOS, `LIB` does not
exclude `lib/`.

## 9. Bad command-line arguments are reported, not raised

**Gem.** Only `OptionParser::InvalidOption` is rescued. A bad, missing,
ambiguous or needless argument, or a non-integer exit code, ends in a Ruby
backtrace.

**Port.** One line in OptionParser's words, always naming the long flag (e.g.
`Error: invalid argument: --format foo`), and exit 1. Abbreviations work as
unique prefixes only (OptionParser's word-wise `--n-c` matching does not);
`-f=json` is accepted; every argument is checked before `-v`, `-h` or `-l` runs.

## 10. The program is `reek-rs`

Help, version and usage examples say `reek-rs`; `--version` prints the port's
version.

## 11. XML report for STDIN

The gem raises `Errno::ENOENT` from `File.realpath("STDIN")`. The port prints
the origin as it is.

## 12. `--todo` with a broken source

The gem crashes with a backtrace and exit 1. The port prints the source's error,
exits 1 and writes no file. A file it cannot write is
`Error: cannot write .reek.yml: …`, exit 1.

## 13. HTML report escaping

Values are HTML-escaped (`&`, `<`, `>`); the gem's ERB template does not escape
them. Otherwise the page is the gem's, byte for byte.

## 14. `--sort-by smelliness` ties

Ruby's `sort_by` is not stable. The port sorts stably and then reverses, so
sources with equal counts come out in reverse discovery order — which is what
the gem printed on every case tried.

## 15. I/O failures

Standard input or the working directory that cannot be read is
`Error: <message>` and exit 1; the gem crashes with a backtrace. An unreadable
source is, as in the gem, a "cannot be processed by Reek" message on stderr
and the run goes on; its detail is the system's message ("Permission denied")
rather than Ruby's `Errno` text. A report that cannot be written (a full disk)
is one `cannot write to stdout` message and exit 1.

## 16. YAML report corner cases

The emitter follows Psych and libyaml (style choice, quoting, 80-column
folding) and is byte-identical on `tests/fixtures/psych_yaml.jsonl`. Not
ported: the `...` document end marker after a `|+` literal (a string ending in
two or more newlines), Psych's quoting of strings that look like unparseable
times or dates, and `!ruby/regexp` for regexps in `--todo` output (printed as
`/src/`).

## 17. `it` is a local variable

**Gem.** parser 3.3 reads the Ruby 3.4 implicit block parameter in
`[1].each { it }` as a method call, `(send nil :it)`. Detectors then count it as
a call on `self` — a method using `it` is never a `UtilityFunction`, for
example.

**Port.** `(lvar :it)`; the block's args stay `(args)`. A file that only parses
under the Ruby 3.3 fallback (see `source.rs`) gets `(send nil :it)`, as in the
gem.

## 18. Ruby 3.4+ syntax is examined

**Gem.** Syntax newer than parser 3.3 knows (`def f(&nil)`, a line starting
with `&&` or `||`, …) is a syntax error and the file is skipped.

**Port.** Prism parses it, and the lowering follows Prism's own translator to
the parser gem's AST (e.g. `(blocknilarg)`).

## 19. Heredoc inside a squiggly heredoc's interpolation

**Gem.** parser 3.3's lexer repeats the inner heredoc's body and terminator as
extra string parts in `<<~EOS … #{<<~IN} … IN … EOS`.

**Port.** The tree follows Ruby: the inner heredoc appears once.

## 20. Constants with a non-ASCII capital

**Gem.** `Ü = 2` is `(lvasgn :Ü …)`. **Port.** `(casgn nil :Ü …)`, as Ruby
reads it.

## 21. Option patterns that do not compile

**Gem.** Names are matched with `name.match(pattern)`, so a plain String in
`accept`/`reject` is compiled with `Regexp.new`. A String Onigmo rejects
(`"("`), or a value that is neither a String nor a Regexp in a source comment
(`accept: 42`), raises, and the whole source is reported as incomprehensible.

**Port.** Strings are compiled with the `regex` crate (see 2). A String it
cannot compile, or a value of another type, matches no name, and the rest of
the source is still examined. Example:
`# :reek:UncommunicativeMethodName { accept: ['('] }` on `def x; end` — the
gem gives up on the file, the port reports `x`.

## 22. `DataClump` with a negative `max_copies`

**Gem.** `max_copies: -1` makes `combination(0)` yield one empty combination;
`[].inject(:&)` is `nil`, `nil.compact` raises, and the whole file is reported
as an `IncomprehensibleSourceError`.

**Port.** No `DataClump` warning for that context; the file's other smells are
still reported. Example: `# :reek:DataClump { max_copies: -1 }` above
`class Alfa; def a(x, y); end; end`.
