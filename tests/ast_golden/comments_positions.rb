#!/usr/bin/env ruby
# frozen_string_literal: true

# Leading comment for A
# second line
class A
  # comment for b
  def b # decorating def line
    c # decorating c
    # trailing in body
  end

  # before d
  def d; end # after d

  # dangling at end of class
end

x = [ # in array
  1, # one
  2  # two
]

y = foo( # args
  a: 1, # a
  b: 2
)

z = <<~EOS # heredoc decoration
  body
EOS
# after heredoc

a if b # postfix
while c # loop
  d
end
=begin
block comment
=end
e # last
# final
