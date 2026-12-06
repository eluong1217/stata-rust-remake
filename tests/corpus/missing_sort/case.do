clear
input byte b float x double d str3 s
 5   .b   1.5     "b"
.z    3   .       ""
 .    .  -2       "a"
-1   -1   .a      "B"
.a   .a   .z      ""
 5    3   1e300   "a"
 .    .   0       "a"
100 -0.5 -1e300   "ab"
end
save input, replace

use input, clear
count if x == .
count if x >= .
count if x > 1e30
count if missing(x)
count if x < .
count if b > 100
count if d < .a
count if s == ""

sort x, stable
list, nolabel

sort b s, stable
list, nolabel

sort d, stable
list, nolabel

sort s x, stable
list, nolabel

save expected, replace
