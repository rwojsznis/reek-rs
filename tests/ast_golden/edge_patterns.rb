case x
in [Integer => a, *] if a > 0 then 1
in {name: String => n, **} unless n.empty?
  2
in [[a, b], c]
in ^(x + 1) | nil
end
x => [a, *rest]
x => {a: {b:}}
x in [*, 1, *post]
config => {db: {user:}}
case x
in Foo::Bar(a:, b: [c])
in ::Baz[*]
in -1..1
in ..0
in "str" | :sym
in /re/
in true | false
in __FILE__
end
