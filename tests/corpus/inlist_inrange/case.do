clear
input byte id float x str6 s
1 1 "a"
2 3 "b"
3 . "c"
4 5 ""
5 .a "a"
end
save input, replace

use input, clear
generate byte in1 = inlist(x, 1, 3)
generate byte in2 = inlist(x, 1, .)
generate byte in3 = inlist(s, "a", "c")
generate byte r1 = inrange(x, 2, 4)
generate byte r2 = inrange(x, ., 3)
generate byte r3 = inrange(x, 3, .)
generate byte r4 = inrange(x, ., .)
generate byte r5 = inrange(s, "a", "b")
list
count if inlist(x, 1, 5)
capture generate byte bad1 = inlist(x, "a")
display _rc
capture generate byte bad2 = inlist(s, 1)
display _rc
capture generate byte bad3 = inrange(x, "a", 3)
display _rc
save expected, replace
