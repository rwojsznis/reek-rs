def a # 1
  # 2
end # 3
# 4
class B # 5
end
foo(a, # 1
    b) # 2
bar # 3

# 4
if a # 1
  b # 2
elsif c # 3
  d
else # 4
end # 5
x = [
  # 1
  a,
  # 2
]
a, b = c # 1
d if e # 2
f while g # 3
foo do # 1
  bar # 2
end # 3
x = <<~A + <<~B # 1
  a
A
  b
B
# 2
y
case a # 1
when b # 2
  c # 3
end
begin # 1
  a # 2
rescue # 3
  b
ensure # 4
end # 5
{
  a: 1, # 1
  # 2
  b: 2
} # 3
def a
  b

  # trailing
end
module A
  # 1
end
a = 1
# x

# y
