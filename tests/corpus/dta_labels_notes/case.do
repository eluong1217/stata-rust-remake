clear
set obs 3
gen byte sex = _n - 1
label define sexlbl 0 "male" 1 "female" 2 "other"
label values sex sexlbl
notes: first dataset note
notes sex: variable note
save input, replace

use input, clear
label list
notes
save expected, replace
