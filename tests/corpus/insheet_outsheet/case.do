insheet using tabbed.raw, clear
describe
list
insheet using c.csv, clear
list
insheet using c.csv, clear case
describe
insheet using c.csv, clear nonames
list
insheet using c.csv, clear double
describe
insheet using semi.txt, clear delimiter(";")
list
insheet using semi.txt, clear
list
insheet p q r using c.csv, clear
list
capture noisily insheet p q using c.csv, clear
capture noisily insheet p q r s using c.csv, clear
capture noisily insheet using c.csv
capture noisily insheet using c.csv, clear tab comma
capture noisily insheet using c.csv, clear comma delimiter(";")
capture noisily insheet using c.csv, clear delimiter("ab")
capture noisily insheet using nothere.csv, clear
insheet using multi.csv, clear
list
insheet using text.csv, clear
list
capture noisily insheet using reserved.csv, clear
import delimited using data.csv, clear bindquote(nobind) delimiters(";") asdouble
replace b = .a in 3
label define yn 1 "one" 2 "two" 4 "four"
label values id yn
format d %9.2f
outsheet using o_a.out, replace
type o_a.out
outsheet using o_b.out, replace comma nolabel
type o_b.out
outsheet using o_c.out, replace noquote nonames
type o_c.out
outsheet id s using o_d.out if id > 1, replace delimiter(";")
type o_d.out
outsheet s using o_e, replace comma
type o_e.out
capture noisily outsheet using o_e.out
capture noisily outsheet using o_f.out, comma delimiter(";")
capture noisily outsheet foo using o_f.out
save expected, replace
