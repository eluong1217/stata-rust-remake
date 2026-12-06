clear
input byte id float price str5 name
  3   1.5   "c"
  1   .     "a"
  2   0     "b"
  5   4.5   "e"
  4   -2    "d"
end
save input, replace

use input, clear
generate x = price * 2
generate double y = id / 3
generate str6 s = name + "xy"
generate z = id if id > 2
generate t = name in 2/3
replace price = 9 if id == 1
replace price = 9
replace price = . if id == 3
replace name = "zz" in 1
replace id = 1000 in 1
replace id = 100000 in 2
replace id = 1.5 in 3
replace name = "abcdefgh" in 1
sort price
describe
gsort -price id
list
gsort -price id, mfirst
list
gsort id -name
list
save expected, replace
