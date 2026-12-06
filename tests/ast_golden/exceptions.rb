begin
  a
rescue
  b
end
begin
  a
rescue A
  b
rescue B, C => e
  c
rescue => @e
  d
else
  e
ensure
  f
end
begin; a; rescue A; end
begin; a; rescue A then b; end
begin
rescue
end
begin
ensure
end
a rescue b
x = a rescue b
x = (a rescue b)
begin
  a
  b
end
begin
end
begin; a; ensure; b; end
begin
  a
rescue A => e.b
end
begin
  a
rescue A => b[0]
end
