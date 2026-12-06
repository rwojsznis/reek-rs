def a
  b
rescue A
  c
end
def a
  b
rescue A => e
  c
else
  d
ensure
  f
end
def a
ensure
  b
end
def a = b rescue c
