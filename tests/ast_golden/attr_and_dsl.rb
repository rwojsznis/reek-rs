class A
  attr_reader :a, :b
  attr_writer :c
  attr_accessor :d
  attr :e, true
  private :f
  private def g; end
  protected
  public
  module_function
  include B
  extend C
  prepend D
  define_method(:h) { |x| x }
  A_CONST = 1
  freeze
end
