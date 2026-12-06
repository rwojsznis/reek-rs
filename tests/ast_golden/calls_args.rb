foo(*a)
foo(**a)
foo(&b)
foo(*a, **b, &c)
foo(a, *b, c)
foo a, &b
foo(&:sym)
foo a: 1
foo(a, b: 2)
foo(1) { }
foo 1 do end
foo(bar 1)
foo bar, baz do end
puts [1].map { _1 }
