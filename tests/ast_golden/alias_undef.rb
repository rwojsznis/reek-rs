alias a b
alias :a :b
alias a? b?
alias $a $b
alias :"a#{b}" c
undef a
undef a, :b, :"c"
alias_method :a, :b
