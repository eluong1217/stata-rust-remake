clear
input byte id float price str5 name
  1   1.5   "a"
  2   .     "b"
  3   0     "c"
end
save input, replace

use input, clear
label variable price "Price in dollars"
label define lbl 1 "one" 2 "two"
capture noisily label define lbl 3 "three"
label define lbl 3 "three", add
label define lbl 2 "TWO", modify
label values id lbl
label list lbl
format price %9.2f
format name %-8s
capture noisily format price %9.0q
notes: dataset note
notes price: price note
notes
describe
label drop lbl
capture noisily label list lbl
save expected, replace
