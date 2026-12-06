"\u{41 42 43}"
"\M-a"
"\C-a\c?"
"\777"
"\xff"
?\s
?\u{41}
?\M-a
?あ
%w[a\
b c\ d]
%W[a#{1}\
b]
%i[a
b]
%I[a#{b}
c]
"a\
\
b"
'a\
b'
"x
\ny"
"\\\
"
"a\nb
c"
%q{a{b}c}
%Q<a<b>#{c}>
%(a(b)c)
:"a\nb"
:'a\'b'
%s{a b}
"#{a}b" \
  "c"
"#@a" "#@@b" "#$c" "#$1" "#$&" "#$`"
`ls`
%x{ls -l}
`#{a} b`
