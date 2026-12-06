foo(
  <<~"EOS",
    #{a # inside
    }
  EOS
  1
)
x = <<~EOS
  a
EOS
# after x
y = 1 # one
