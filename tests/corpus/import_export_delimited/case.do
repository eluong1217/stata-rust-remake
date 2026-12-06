use input, clear
export delimited using out.csv, replace
capture noisily export delimited using out.csv
import delimited using out.csv, clear
describe
list
export delimited id name using out2.csv if id > 1, replace delimiter(";")
import delimited using out2.csv, delimiters(";") clear
list
import delimited using out2.csv, delimiters(";") varnames(nonames) clear
describe
save expected, replace
