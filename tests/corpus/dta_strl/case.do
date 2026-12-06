clear
set obs 3
generate strL text = "short" in 1
replace text = "a much longer string that does not fit in a str# variable" in 2
generate int n = _n
save input, replace

use input, clear
describe
list, nolabel

save expected, replace
