clear
input byte id float price
  1   1.5
  2   2.5
  3   3.5
end
save input, replace

use input, clear
preserve
collapse (mean) price
list
restore
list
capture noisily restore
display _rc
preserve
capture noisily preserve
display _rc
restore, preserve
drop if id > 1
restore
list
preserve
drop in 1
restore, not
list
capture noisily restore
display _rc
