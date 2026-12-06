while a && b do end
until (a or b); end
begin; a; end while b
begin; a; end until b
a while b
loop { break if a }
for a in b do end
for @a, $b in c; end
for a.b in c; end
for A in c; end
begin
  a
rescue A, B
rescue C => e
rescue *D => @e
rescue
else
ensure
end
a rescue b rescue c
x = a rescue b if c
return a rescue b
begin; a; rescue A; b; end
begin
  a
rescue A
  ;
end
begin; a; rescue A then; end
a ? b : c ? d : e
a = if b
  c
elsif d
else
end
if a then elsif b then c end
if a
elsif b; end
if a; elsif b
; end
super
super()
super(a, &b)
super(*a)
super { |x| }
super(1) do end
yield
yield[0]
yield.foo
next
next a
next a, b
next(a)
break *a
redo
retry
return [a]
