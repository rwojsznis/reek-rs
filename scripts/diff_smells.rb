#!/usr/bin/env ruby
# Compares the smells the gem and reek-rs find over a set of Ruby files.
#
# Usage: scripts/diff_smells.rb [--all] [--smell Name,...] [--limit N] [--show N] DIR_OR_FILE...
#
#   REEK_GEM_DIR  the gem checkout (default: ../../ruby/reek from this repo)
#
# Build the Rust side first: `cargo build --release --example smells`. The
# script does not build it, so it uses whatever toolchain your cargo resolves.
#
# Files the gem cannot parse (or errors on) are skipped. A smell matches when
# smell_type, context, lines, message and parameters are all equal. Prints a
# summary per smell type and the first --show differing files.
require 'json'
require 'open3'
require 'set'

repo = File.expand_path('..', __dir__)
gem_dir = ENV.fetch('REEK_GEM_DIR', File.expand_path('../../ruby/reek', repo))
smell_arg = []
limit = nil
show = 20
args = ARGV.dup
if (i = args.index('--smell')) then smell_arg = ['--smell', args[i + 1]]; args.slice!(i, 2) end
smell_arg << '--all' if args.delete('--all')
if (i = args.index('--limit')) then limit = args[i + 1].to_i; args.slice!(i, 2) end
if (i = args.index('--show')) then show = args[i + 1].to_i; args.slice!(i, 2) end

files = args.flat_map { |a| File.directory?(a) ? Dir.glob(File.join(a, '**', '*.rb')) : [a] }.sort
files = files.first(limit) if limit
abort 'no files' if files.empty?

def run(cmd, files, chdir)
  out, status = Open3.capture2(*cmd, stdin_data: files.join("\n"), chdir: chdir)
  abort "failed: #{cmd.join(' ')}" unless status.success?
  out.each_line.to_h { |l| j = JSON.parse(l); [j['path'], j] }
end

bin = File.join(repo, 'target/release/examples/smells')
abort "#{bin} is missing: run `cargo build --release --example smells` first" unless File.executable?(bin)
abs = files.map { File.expand_path(_1) }
gem = run(['ruby', '-Ilib', File.join(repo, 'scripts/smells.rb'), *smell_arg, '-'], abs, gem_dir)
rs = run([bin, *smell_arg, '-'], abs, repo)

per_type = Hash.new { |h, k| h[k] = { both: 0, gem_only: 0, rs_only: 0 } }
skipped = 0
rs_errors = []
diffs = []
abs.each do |path|
  g = gem[path]
  r = rs[path]
  next (skipped += 1) if g.nil? || g['error']
  if r.nil? || r['error']
    rs_errors << [path, r && r['error']]
    next
  end
  gs = g['smells'].to_set
  rss = r['smells'].to_set
  (gs & rss).each { per_type[_1['smell_type']][:both] += 1 }
  (gs - rss).each { per_type[_1['smell_type']][:gem_only] += 1 }
  (rss - gs).each { per_type[_1['smell_type']][:rs_only] += 1 }
  diffs << [path, (gs - rss).to_a, (rss - gs).to_a] unless gs == rss
end

compared = abs.size - skipped
puts format('%d files compared, %d skipped (gem error), %d reek-rs errors, %d files differ',
            compared, skipped, rs_errors.size, diffs.size)
puts format('%-30s %8s %9s %8s', 'smell', 'match', 'gem-only', 'rs-only')
per_type.sort.each { |t, c| puts format('%-30s %8d %9d %8d', t, c[:both], c[:gem_only], c[:rs_only]) }
rs_errors.first(show).each { |p, e| puts "reek-rs error: #{p}: #{e}" }
diffs.first(show).each do |path, gem_only, rs_only|
  puts "\n== #{path}"
  gem_only.each { puts "  gem only: #{JSON.generate(_1)}" }
  rs_only.each { puts "  rs only:  #{JSON.generate(_1)}" }
end
exit(diffs.empty? && rs_errors.empty? ? 0 : 1)
