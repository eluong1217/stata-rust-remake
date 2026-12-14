import delimited using data.csv, clear bindquote(nobind) delimiters(";") asdouble
gen float f = d
replace b = .a in 3
label define yn 1 "one" 2 "two" 4 "four"
label values id yn
export delimited using o_a.csv, replace
type o_a.csv
export delimited using o_b.csv, replace nolabel
type o_b.csv
export delimited using o_c.csv, replace quote
type o_c.csv
export delimited id s using o_d.csv if id > 1, replace delimiter(tab) novarnames
type o_d.csv
export delimited s using o_e.csv, replace delimiter(";")
type o_e.csv
export delimited using o_f, replace
type o_f.csv
capture noisily export delimited using o_f.csv
capture noisily export delimited using o_g.csv, delimiter("ab")
capture noisily export delimited foo using o_g.csv
capture noisily export delimited using o_g.csv, datafmt
save expected, replace
