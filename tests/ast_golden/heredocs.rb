a = <<EOS
plain
EOS
b = <<-EOS
  dash
  EOS
c = <<~EOS
  squiggly
    indented
  back
EOS
d = <<~EOS
  #{x} first
  then #{y}
EOS
e = <<~'EOS'
  raw #{x}
EOS
f = <<EOS
EOS
foo(<<~ONE, <<~TWO)
  one
ONE
  two
TWO
g = <<~EOS.strip
  stripped
EOS
h = <<~`CMD`
  ls #{dir}
CMD
i = <<~EOS
  a \
  b
EOS
j = <<-"EOS"
  quoted #{z}
  EOS
