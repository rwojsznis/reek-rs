foo { it }
foo { it.bar(it) }
-> { it * 2 }
foo { it; bar { it } }
foo { |x| it() }
