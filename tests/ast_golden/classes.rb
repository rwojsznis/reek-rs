class A; end
class A < B; end
class A::B < C::D
  def a; end
end
class ::A; end
class << self
  def a; end
end
class A
  class << self
    attr_reader :a
  end
end
module A; end
module A::B
  module C
  end
end
class A
  b
rescue
  c
end
A = Class.new(B) do
  def a; end
end
A = Struct.new(:a, :b)
