foo { }
foo { |a| }
foo { || }
foo { |a, b| }
foo { |a,| }
foo { |(a, b)| }
foo { |a, (b, c)| }
foo { |*a| }
foo { |a = 1| }
foo { |a:, b: 2| }
foo { |**k| }
foo { |&b| }
foo { |a; b, c| }
foo do |a| a end
foo { _1 }
foo { _1 + _2 }
foo.bar { |x| x }.baz
foo(&blk)
foo.each_with_index do |(a, b), i|
end
foo { |a, *| }
foo { |*, a| }
