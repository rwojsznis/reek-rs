a, (b, (c, *d)), *e, f = g
*a = b
a, b = (c, d = e)
(a, b), = c
for a, (b, c) in d; end
def a(b, (c, d), *e, (f, *g), h:, **i); end
proc { |a, (b, *c), d| }
def a = b rescue c
def self.a(b) = b
x = def a; end
private def a = 1
def a(*, &); b(*, &); end
def a(**); {**}; end
def a(*); [*]; end
foo { |a, b = 1, *c, d, e:, f: 2, **g, &h| }
foo { |;a| }
foo { |a;b| }
foo do |(a, b), c| end
foo { |a, | }
foo { _1.bar(_2) }
foo { [_1, _9] }
-> { _1 }
foo { _1; bar { _1 } }
->(a, b = 1, *c, d:, &e) do end
lambda do |x| end
-> x, y { }
->() { }
