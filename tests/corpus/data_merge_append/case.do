clear
input byte id float price str5 name
  1   1.5   "a"
  2   .     "b"
  3   0     "c"
  4   4.5   "d"
end
save master, replace
clear
input byte id float qty
  2   20
  4   40
  5   50
  5   51
end
save using_dup, replace
clear
input byte id float qty
  2   20
  4   40
  5   50
end
save using, replace
use master, clear
merge 1:1 id using using
list
use master, clear
merge 1:1 id using using, keep(match) gen(flag) noreport
list
use master, clear
capture noisily merge 1:1 id using using, assert(match)
use master, clear
capture noisily merge 1:1 id using using_dup
merge m:1 id using using_dup, keepusing(qty) nogenerate
use master, clear
capture noisily merge 1:1 nosuch using using
use master, clear
append using using, generate(src)
list
save expected, replace
