# Places where the gem's lexer or grammar differs from Ruby (and from Prism),
# which reek-rs follows.
x = - 1
y = + 2.5
z = - 1.abs
w = - 3.times { }
v = - 2 ** 2
"#$& #$` #$' #$+ #$1"
a = <<'EOS'
back\\slash \' kept
EOS
b = <<-'EOS'
  two\\\\four
  EOS
/\cA\C-b\c?/
%r{a\cJb}
/#{c}\cA/
begin
  d
rescue E
  ;
end
begin; d; rescue E then; end
a, ((b, c)) = d
((a, b)), c = d
a, (((*b))) = c
foo { _1; bar { _1 } }
foo { |x| it }
a[&b]
