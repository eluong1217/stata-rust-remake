import delimited using t.csv, clear
describe
import delimited using t.csv, clear asdouble
describe
import delimited using t.csv, clear asfloat
describe
import delimited using t.csv, clear stringcols(1)
list
import delimited using t.csv, clear stringcols(_all)
describe
import delimited using t.csv, clear numericcols(3)
list
describe
import delimited using sp.txt, clear delimiters(" ", collapse)
list
import delimited using sp.txt, clear delimiters(" ")
list
import delimited using m.txt, clear delimiters("||")
list
import delimited using m.txt, clear delimiters("||", asstring)
list
import delimited using mix.txt, clear delimiters(whitespace)
list
import delimited using tab.txt, clear delimiters(tab)
list
save expected, replace
