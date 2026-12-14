import delimited using q.csv, clear bindquote(strict)
list
import delimited using q.csv, clear
list
import delimited using nb.csv, clear bindquote(nobind)
list
import delimited using q.csv, clear bindquote(strict) stripquote(no)
list
import delimited using q.csv, clear bindquote(strict) stripquote(yes)
list
import delimited using odd.csv, clear
list
capture noisily import delimited using q.csv, clear bindquote(foo)
capture noisily import delimited using q.csv, clear stripquote(foo)
save expected, replace
