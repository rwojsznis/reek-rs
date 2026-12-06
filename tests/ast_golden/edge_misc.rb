alias foo bar
alias + -
alias :[] :fetch
undef +, :-, []
alias $new $old
defined?(yield)
defined?(super)
defined?(@@a)
defined?($1)
defined? a && b
ünïcödé = 1
ünïcödé
def λ(α) = α
x = "zażółć" # komentarz ąę
y = :ä
a ||= b ||= c
a = b += 1
A ||= begin; 1; end
@a ||= {}
$a += 1
@@a &&= 1
A::B::C ||= 1
a = b = c = 1
a.b = c.d = 1
a[1] = b[2] = 3
x = *a, *b
x = 1, *a
a = (1; 2)
a = ()
not()
!()
not(a)
!(a)
not a == b
foo.
  bar
foo
  &.bar
foo # c
  .bar
class Foo < Struct.new(:a); end
class Foo::Bar < ::Baz; end
class << obj; end
module Foo; module_function; end
x = __method__
y = __dir__
z = __FILE__ + __LINE__.to_s
w = __ENCODING__.name
A = 1 if B
::A ||= 1
A::B = C::D = 1
