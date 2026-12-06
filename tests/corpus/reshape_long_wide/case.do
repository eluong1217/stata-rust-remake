clear
input byte id str1 sex float inc1 float inc2 float inc3
  1 "m" 10 11 12
  2 "f" 20 .  22
  3 "m" 30 31 32
end
save input, replace

use input, clear
reshape long inc, i(id) j(year)
list
reshape wide inc, i(id) j(year)
list

use input, clear
rename inc1 incA
rename inc2 incB
rename inc3 incC
reshape long inc, i(id) j(period) string
list
reshape wide inc, i(id) j(period) string
save expected, replace
