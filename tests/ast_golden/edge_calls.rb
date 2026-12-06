foo(x:, y:)
foo x:, y:
h = {x:, "y": 2, Z:}
a&.b&.c ||= 1
a&.b += 1
a.b.c = 1
a::B ||= 2
foo::Bar.baz
foo::bar()
a.b(c) { |d| e }.f { g }
a.b c do |d| end.e
x = a.b do end
return foo do end
foo[1] ||= 2
foo[1, *a] += 1
foo.bar[1] &&= 2
foo[] += 1
puts(*a, **h, &b)
puts *a
puts -a
puts - a
puts !a
puts :a
puts ::A
puts [1]
puts [1].size
a.()
a&.()
a::()
A::B()
A::B 1
foo.bar=1
foo&.bar=(1)
p a: 1 do end
foo a => b, c => d
foo "a": 1
foo(:a => 1, b: 2)
