a = <<~EOS
  #{x}
  y
EOS
a = <<~EOS

  x

    y
EOS
a = <<~EOS
	x
	  y
EOS
a = <<~EOS
  x \
  y
EOS
a = "#{<<~EOS}"
  inner
EOS
foo(<<~A, b: <<~B)
  a
A
  b
B
a = <<~EOS
  a#{b}c
  #{d}
EOS
a = <<-EOS.split("\n").map(&:strip)
  x
  y
  EOS
a = <<EOS
\tx\
y
EOS
x = [<<~A, <<~B]
  one
A
  two
B
a = <<~EOS # c
  x
EOS
b # d
a = <<~'EOS'
  x \\ y \n
    z
EOS
a = <<~EOS
  \#{x} y
    \#{z}
EOS
a = <<~EOS
    #{x}
  y
EOS
