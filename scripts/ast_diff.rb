#!/usr/bin/env ruby
# Compares the AST reek-rs builds with the one the gem builds, file by file.
#
# Usage: ruby scripts/ast_diff.rb [options] PATH...
#
#   PATH          a .rb file, or a directory searched for **/*.rb
#   --mode M      plain | lines | ranges (default: ranges)
#   --comments    compare the comment association too
#   --sample N    compare a random sample of N files (seed: --seed, default 1)
#   --jobs N      Ruby dumper processes to run in parallel (default: 8)
#   --show N      print the first differing subtree of the first N mismatches
#                 (default: 20)
#   --list FILE   write the paths of the mismatching files to FILE
#
# The gem checkout defaults to ../../ruby/reek from the repository root;
# override it with REEK_GEM_DIR. Build the Rust dumper first, with
# `cargo build --release --example dump_ast`.
#
# Normalisation: parser 3.3 reads the implicit block parameter `it` as a
# method call; reek-rs reads it as a local variable (accepted diff). A gem
# `(send@L nil :"it")` counts as equal to a reek-rs `(lvar@L :"it")` at the
# same location.
require 'optparse'
require 'open3'
require 'shellwords'

ROOT = File.expand_path('..', __dir__)
GEM_DIR = File.expand_path(ENV.fetch('REEK_GEM_DIR', File.join(ROOT, '../../ruby/reek')))

opts = { mode: 'ranges', comments: false, sample: nil, seed: 1, jobs: 8, show: 20, list: nil }
OptionParser.new do |o|
  o.on('--mode M') { opts[:mode] = _1 }
  o.on('--comments') { opts[:comments] = true }
  o.on('--sample N', Integer) { opts[:sample] = _1 }
  o.on('--seed N', Integer) { opts[:seed] = _1 }
  o.on('--jobs N', Integer) { opts[:jobs] = _1 }
  o.on('--show N', Integer) { opts[:show] = _1 }
  o.on('--list FILE') { opts[:list] = _1 }
end.parse!

files = ARGV.flat_map do |path|
  File.directory?(path) ? Dir.glob(File.join(path, '**', '*.rb'), File::FNM_DOTMATCH).select { File.file?(_1) } : [path]
end.map { File.expand_path(_1) }.uniq.sort
files = files.sample(opts[:sample], random: Random.new(opts[:seed])).sort if opts[:sample]
abort 'no files' if files.empty?

flags = []
flags << "--#{opts[:mode]}" unless opts[:mode] == 'plain'
flags << '--comments' if opts[:comments]

def parse_dump(text)
  out = {}
  current = nil
  text.each_line do |line|
    if line.start_with?('== ')
      current = line[3..].chomp
      out[current] = +''
    elsif current
      out[current] << line
    end
  end
  out
end

# The gem's dumps, from `jobs` Ruby processes over slices of the list.
def gem_dumps(files, flags, jobs)
  slices = files.each_slice((files.size.to_f / jobs).ceil).to_a
  threads = slices.map do |slice|
    Thread.new do
      cmd = ['ruby', '-Ilib', File.join(ROOT, 'scripts/dump_ast.rb'), *flags, *slice]
      out, err, = Open3.capture3(*cmd, chdir: GEM_DIR)
      warn err unless err.empty?
      parse_dump(out)
    end
  end
  threads.map(&:value).reduce({}, :merge)
end

def rust_dumps(files, flags)
  bin = File.join(ROOT, 'target/release/examples/dump_ast')
  File.executable?(bin) || abort("#{bin} is missing: run `cargo build --release --example dump_ast`")
  out = +''
  files.each_slice(2000) do |slice|
    o, err, = Open3.capture3(bin, *flags, *slice)
    warn err unless err.empty?
    out << o
  end
  parse_dump(out)
end

IT_SEND = /\(send(@[0-9:-]+)? nil :"it"\)/

def normalise_it(gem, rust)
  gem.gsub(IT_SEND) do |m|
    lvar = "(lvar#{Regexp.last_match(1)} :\"it\")"
    rust.include?(lvar) ? lvar : m
  end
end

# A tiny reader for the dump format, to point at the first differing subtree.
def tokenize(str)
  str.scan(/\(|\)|"(?:[^"\\]|\\.)*"|:"(?:[^"\\]|\\.)*"|[^\s()]+/)
end

def read_tree(tokens)
  tok = tokens.shift
  return tok unless tok == '('

  list = []
  list << read_tree(tokens) while tokens.first && tokens.first != ')'
  tokens.shift
  list
end

def unparse(tree)
  tree.is_a?(Array) ? "(#{tree.map { unparse(_1) }.join(' ')})" : tree.to_s
end

def first_difference(a, b)
  return [a, b] unless a.is_a?(Array) && b.is_a?(Array) && a.size == b.size && a.first == b.first

  a.zip(b).each do |x, y|
    next if x == y
    return first_difference(x, y) if x.is_a?(Array) && y.is_a?(Array) && x.first == y.first && x.size == y.size

    return x.is_a?(Array) || y.is_a?(Array) ? [x, y] : [a, b]
  end
  [a, b]
end

def clip(str, max = 400)
  str.size > max ? "#{str[0, max]}…" : str
end

def explain(gem, rust)
  g_lines = gem.lines
  r_lines = rust.lines
  if g_lines.first != r_lines.first
    g = read_tree(tokenize(g_lines.first.to_s))
    r = read_tree(tokenize(r_lines.first.to_s))
    x, y = first_difference(g, r)
    "    gem:  #{clip(unparse(x))}\n    rust: #{clip(unparse(y))}"
  else
    diff = (g_lines - r_lines).first(3).map { "    gem:  #{clip(_1.chomp)}" } +
           (r_lines - g_lines).first(3).map { "    rust: #{clip(_1.chomp)}" }
    diff.join("\n")
  end
end

gem = gem_dumps(files, flags, opts[:jobs])
rust = rust_dumps(files, flags)

stats = Hash.new(0)
mismatches = []
files.each do |path|
  g = gem[path]
  r = rust[path]
  stats[:files] += 1
  if g.nil? || g.start_with?('!! ')
    stats[:gem_unparsable] += 1
    stats[:both_unparsable] += 1 if r&.start_with?('!! ')
    next
  end
  stats[:compared] += 1
  if r.nil?
    mismatches << [path, g, '(missing)']
    next
  end
  g = normalise_it(g, r)
  if g == r
    stats[:matched] += 1
  else
    mismatches << [path, g, r]
  end
end

mismatches.first(opts[:show]).each do |path, g, r|
  puts "MISMATCH #{path}"
  puts r.start_with?('!! ') ? "    rust: #{r.chomp}" : explain(g, r)
end
mismatches.drop(opts[:show]).each { |path, _, _| puts "MISMATCH #{path}" } if opts[:show].positive?
File.write(opts[:list], mismatches.map(&:first).join("\n") + "\n") if opts[:list]

rust_errors = mismatches.count { |_, _, r| r.start_with?('!! ') }
pct = stats[:compared].zero? ? 0 : (100.0 * stats[:matched] / stats[:compared])
puts
puts "files:           #{stats[:files]}"
puts "gem-unparsable:  #{stats[:gem_unparsable]} (reek-rs also fails on #{stats[:both_unparsable]})"
puts "compared:        #{stats[:compared]}"
puts "matched:         #{stats[:matched]} (#{format('%.3f', pct)}%)"
puts "mismatched:      #{mismatches.size} (reek-rs fails to parse #{rust_errors})"
exit(mismatches.empty? ? 0 : 1)
