(begin@1:0-86 (send@1:0-51 nil :"foo" (dstr@2:7-15 (begin@3:21-39 (send@3:23-24 nil :"a")) (str@4:39-40 "\n")) (int@6:48-49 1)) (lvasgn@8:52-62 :"x" (str@8:56-62 "a\n")) (lvasgn@12:81-86 :"y" (int@12:85-86 1)))
c send@3:23-24 ["# inside"]
c lvasgn@12:81-86 ["# after x"]
c int@12:85-86 ["# one"]
