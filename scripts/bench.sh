#!/usr/bin/env bash
# Benchmarks the gem's CLI against this checkout's release build on one or more
# Ruby source trees, and rewrites the README table between the bench markers.
#
# Usage: scripts/bench.sh DIR... [-- hyperfine options...]
#
#   REEK_GEM_DIR  the gem checkout (default: ../../ruby/reek from this repo)
#   RS_BIN        the binary to measure (default: target/release/reek-rs;
#                 build it first with `cargo build --release`)
#
# Both tools run with `--no-color -f json` from an empty directory, so no
# .reek.yml applies. Exit code 2 means "smells found" and is not a failure.
# Hyperfine options replace the default `--warmup 1`. Needs hyperfine and jq.
set -euo pipefail
export LC_ALL=en_US.UTF-8

repo=$(cd "$(dirname "$0")/.." && pwd)
readme=$repo/README.md
gem_dir=${REEK_GEM_DIR:-$repo/../../ruby/reek}
gem_dir=$(cd "$gem_dir" && pwd)
rs_bin=${RS_BIN:-$repo/target/release/reek-rs}

dirs=()
while [[ $# -gt 0 && $1 != -- ]]; do
  dirs+=("$(cd "$1" && pwd)")
  shift
done
[[ ${1:-} == -- ]] && shift
opts=("$@")
[[ ${#opts[@]} -eq 0 ]] && opts=(--warmup 1)
[[ ${#dirs[@]} -gt 0 ]] || { echo "usage: scripts/bench.sh DIR... [-- hyperfine options]" >&2; exit 2; }
[[ -x $rs_bin ]] || { echo "$rs_bin is missing: run cargo build --release" >&2; exit 2; }
grep -q '^<!-- bench:start -->$' "$readme" && grep -q '^<!-- bench:end -->$' "$readme" ||
  { echo "README.md has no bench markers" >&2; exit 2; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/cwd"

fmt() { awk -v t="$1" 'BEGIN { if (t < 1) printf "%d ms", t * 1000 + 0.5; else printf "%.2f s", t }'; }

rows=()
for dir in "${dirs[@]}"; do
  # Relative to the tree, so a hidden directory *above* it (~/.local) does not
  # hide every file; reek skips hidden directories inside it.
  files=$(cd "$dir" && find . -name '*.rb' -not -path '*/.*' | wc -l | tr -d ' ')
  label=$(basename "$dir")
  [[ $label == lib ]] && label="$(basename "$(dirname "$dir")")/lib"
  (cd "$tmp/cwd" && hyperfine "${opts[@]}" --ignore-failure=2 --export-json "$tmp/run.json" \
    -n reek "ruby -I$gem_dir/lib $gem_dir/bin/reek --no-color -f json $dir" \
    -n reek-rs "$rs_bin --no-color -f json $dir" >&2)
  gem=$(jq '.results[0].summary.time_wall_clock.mean' "$tmp/run.json")
  rs=$(jq '.results[1].summary.time_wall_clock.mean' "$tmp/run.json")
  speedup=$(awk -v g="$gem" -v r="$rs" 'BEGIN { printf "%d×", g / r + 0.5 }')
  rows+=("\`$label\` ($files files)|$(fmt "$gem")|**$(fmt "$rs")**|$speedup")
done

machine=$(uname -sm)
if [[ $(uname) == Darwin ]]; then
  hw=$(system_profiler SPHardwareDataType)
  machine="$(sed -n 's/^ *Model Name: //p' <<<"$hw") $(sed -n 's/^ *Chip: Apple //p' <<<"$hw")"
fi
gem_version=$(ruby -I"$gem_dir/lib" -e 'require "reek/version"; print Reek::Version::STRING')
ruby_version=$(ruby -e 'print RUBY_VERSION')
# The pinned toolchain, which release builds use; a version manager's shim may
# answer `rustc -V` with another one.
rust_version=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$repo/rust-toolchain.toml")

{
  echo "| Source tree | reek | reek-rs | Speed-up |"
  echo "|---|---|---|---|"
  for row in "${rows[@]}"; do echo "| ${row//|/ | } |"; done
  echo
  echo "(mean of [hyperfine](https://github.com/sharkdp/hyperfine) runs, \`-f json\`, no configuration; $machine, reek $gem_version, Ruby $ruby_version, Rust $rust_version)"
} >"$tmp/block"

awk -v block="$tmp/block" '
  /^<!-- bench:end -->$/ { while ((getline l < block) > 0) print l; skip = 0 }
  !skip { print }
  /^<!-- bench:start -->$/ { skip = 1 }
' "$readme" >"$tmp/README.md"
mv "$tmp/README.md" "$readme"
echo "Updated $readme"
