#!/usr/bin/env bash
# Regenerates tests/ast_golden/*.sexp from the gem: for each NAME.rb there,
# NAME.sexp is `scripts/dump_ast.rb --ranges --comments NAME.rb`, without the
# `==` line. The origin (`__FILE__`) is the bare file name, as in
# tests/ast_parity.rs.
#
# tests/ast_golden/departures/ is not touched: its .sexp files hold what
# reek-rs gives where it departs from the gem on purpose, and are written by
# hand.
#
# The gem checkout defaults to ../../ruby/reek from the repository root;
# override it with REEK_GEM_DIR.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
gem_dir=${REEK_GEM_DIR:-$root/../../ruby/reek}
dir=$root/tests/ast_golden

cd "$dir"
shopt -s nullglob
files=(*.rb)
if [ ${#files[@]} -eq 0 ]; then
  echo "no .rb files in $dir" >&2
  exit 1
fi

ruby -I"$gem_dir/lib" "$root/scripts/dump_ast.rb" --ranges --comments "${files[@]}" |
  ruby -e '
    out = nil
    STDIN.each_line do |line|
      if line.start_with?("== ")
        out&.close
        out = File.open(line[3..].chomp.sub(/\.rb\z/, ".sexp"), "w")
      else
        out.write(line)
      end
    end
    out&.close
  '

failed=$(grep -l '^!! ' -- *.sexp || true)
if [ -n "$failed" ]; then
  echo "the gem cannot parse:" >&2
  echo "$failed" >&2
  exit 1
fi
echo "regenerated ${#files[@]} golden files in $dir"
