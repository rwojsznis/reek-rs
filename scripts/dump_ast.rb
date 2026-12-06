# Dumps the parser-gem AST that Reek builds, in the format of `Node::sexp`
# (reek-rs), so the two can be compared byte for byte.
#
# Usage (from the gem checkout; `-Ilib` loads its reek, and parser and prism
# come from the installed gems, which should match its Gemfile.lock):
#
#   ruby -Ilib dump_ast.rb [--lines|--ranges] [--comments] FILE...
#   ruby -Ilib dump_ast.rb [--lines|--ranges] [--comments] -e CODE
#
#   --lines     each node's first line after its type: (send@3 nil ...)
#   --ranges    line and byte range: (send@3:10-17 nil ...)
#   --comments  after the tree, one line per node that has comments, in
#               preorder: `c <type>@<line>:<start>-<end> ["# text", ...]`
#
# With FILE arguments every file is printed as `== FILE` and its dump; a file
# the gem cannot parse prints `!! <error>` instead. Each file's origin (the
# value of `__FILE__`) is the path exactly as given. With -e the origin is
# `string`, as for a String source in Reek, and there is no `==` line.
#
# Normalisations, mirrored by reek-rs's dumper:
# - a node without a location (the inner `Encoding` const of __ENCODING__)
#   prints as line 0, range 0-0;
# - strings and symbols that are not valid UTF-8 are scrubbed (U+FFFD) before
#   they are JSON-quoted;
# - ranges are byte offsets into the source after Parser's CRLF -> LF
#   normalisation (Parser itself counts characters).
require 'reek'
require 'json'

mode = :plain
mode = :lines if ARGV.delete('--lines')
mode = :ranges if ARGV.delete('--ranges')
with_comments = ARGV.delete('--comments')

# Maps Parser's character offsets to byte offsets.
class Offsets
  def initialize(source)
    @ascii = source.ascii_only?
    return if @ascii

    @bytes = [0]
    source.each_char { |c| @bytes << (@bytes.last + c.bytesize) }
  end

  def [](pos)
    @ascii ? pos : @bytes.fetch(pos, @bytes.last)
  end
end

def quote(str)
  s = str.dup.force_encoding(Encoding::UTF_8)
  s = s.scrub("�") unless s.valid_encoding?
  s.to_json
end

# A String child keeps its invalid bytes as `\xHH` escapes, as the lowering
# does: the gem's nodes keep the bytes, so two literals that differ only there
# must not dump alike.
def quote_str(str)
  s = str.dup.force_encoding(Encoding::UTF_8)
  unless s.valid_encoding?
    s = s.scrub { |bad| bad.bytes.map { |b| format('\\x%02X', b) }.join }
  end
  s.to_json
end

def at(node, mode, offsets)
  expr = node.loc&.expression
  case mode
  when :plain then ''
  when :lines then "@#{expr ? expr.line : 0}"
  else
    expr ? "@#{expr.line}:#{offsets[expr.begin_pos]}-#{offsets[expr.end_pos]}" : '@0:0-0'
  end
end

def dump(node, mode, offsets)
  case node
  when Parser::AST::Node
    "(#{node.type}#{at(node, mode, offsets)}#{node.children.map { " #{dump(_1, mode, offsets)}" }.join})"
  when nil then 'nil'
  when Symbol then ":#{quote(node.to_s)}"
  when String then quote_str(node)
  else node.inspect
  end
end

def each_node(node, &block)
  return unless node.is_a?(Parser::AST::Node)

  yield node
  node.children.each { |child| each_node(child, &block) }
end

def comment_lines(ast, comments, offsets)
  map = Parser::Source::Comment.associate_by_identity(ast, comments)
  out = []
  each_node(ast) do |node|
    next unless map.key?(node)

    texts = map[node].map { |c| quote(c.text) }
    out << "c #{node.type}#{at(node, :ranges, offsets)} [#{texts.join(', ')}]"
  end
  out
end

# ref: Reek::Source::SourceCode#parse, minus the TreeDresser (the tree keeps
# its shape) and with comments associated by identity (accepted diff 1).
def dump_source(src, origin, mode, with_comments)
  src = src.dup.force_encoding(Encoding::UTF_8)
  buffer = Parser::Source::Buffer.new(origin, 1)
  buffer.source = src
  ast, comments = Reek::Source::SourceCode.default_parser.parse_with_comments(buffer)
  offsets = Offsets.new(buffer.source)
  lines = [dump(ast || Parser::AST::Node.new(:empty), mode, offsets)]
  lines.concat(comment_lines(ast, comments, offsets)) if with_comments && ast
  lines
rescue StandardError, SyntaxError => e
  ["!! #{e.class}: #{e.message.lines.first.to_s.chomp}"]
end

if ARGV[0] == '-e'
  puts dump_source(ARGV[1], Reek::Source::SourceCode::STRING_IDENTIFIER, mode, with_comments)
else
  $stdout.sync = false
  ARGV.each do |path|
    puts "== #{path}"
    src = begin
      File.binread(path)
    rescue SystemCallError => e
      puts "!! #{e.class}: #{e.message}"
      next
    end
    puts dump_source(src, path, mode, with_comments)
  end
end
