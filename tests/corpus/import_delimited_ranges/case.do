import delimited using n.csv, clear rowrange(3:4)
list
import delimited using n.csv, clear rowrange(3:4) varnames(nonames)
list
import delimited using n.csv, clear rowrange(:3)
list
import delimited using n.csv, clear colrange(2:3)
list
import delimited using n.csv, clear colrange(2:3) varnames(nonames)
list
import delimited using skip.csv, clear varnames(2)
list
capture noisily import delimited using n.csv, clear rowrange(4:2)
capture noisily import delimited using n.csv, clear colrange(3:2)
capture noisily import delimited using n.csv, clear varnames(0)
import delimited using text.csv, clear
list
import delimited using text.csv, clear varnames(1)
list
import delimited using names.csv, clear
describe
import delimited using names.csv, clear case(upper)
describe
import delimited using names.csv, clear case(preserve)
describe
capture noisily import delimited using names.csv, clear case(foo)
save expected, replace
