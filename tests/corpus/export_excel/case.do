clear
input byte id float price str6 name byte grp
  1   1.5   "ann"  1
  2   .     "bob"  2
  3   4.25  ""     3
end
label define g 1 "one" 2 "two"
label values grp g
label variable price "Unit price"
quietly save input, replace
capture erase out.xlsx
export excel using out.xlsx
capture noisily export excel using out.xlsx
display _rc
export excel id price using out.xlsx, replace firstrow(variables)
import excel using out.xlsx, clear
list
use input, clear
export excel id price using out.xlsx, replace firstrow(varlabels) cell(B2)
import excel using out.xlsx, clear
list
use input, clear
export excel id grp using out.xlsx, replace nolabel
import excel using out.xlsx, clear
list
use input, clear
export excel id grp using out.xlsx, replace
import excel using out.xlsx, clear
list
use input, clear
export excel id name using out.xlsx if id > 1, replace sheet("first")
export excel id using out.xlsx, sheet("second")
capture noisily export excel id using out.xlsx, sheet("second")
display _rc
export excel name using out.xlsx if id < 3, sheet("first", modify) cell(D1)
export excel price using out.xlsx, sheet("second", replace)
import excel using out.xlsx, sheet("first") clear
list
import excel using out.xlsx, sheet("second") clear
list
use input, clear
capture noisily export excel id using out.xlsx, replace firstrow(bogus)
display _rc
capture noisily export excel id using out.xlsx, replace cell(A0)
display _rc
capture noisily export excel using out.xlsx if id > 9, replace
display _rc
capture erase out.xlsx
save expected, replace
