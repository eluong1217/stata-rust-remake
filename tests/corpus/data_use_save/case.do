clear
input byte id float price str5 name
  1   1.5   "a"
  2   .     "b"
  3   0     "c"
  4   4.5   "d"
end
save input, replace
capture noisily save input
save other
capture noisily use input
use input, clear
count
generate z = id * 2
capture noisily use input
use input, clear
use id price using input, clear
describe
use input if id > 1, clear
count
use name using input in 2/3, clear
count
capture noisily use nothere, clear
use "input.dta", clear
quietly save other, replace
save other, replace
save expected, replace
