clear
input byte g float x str1 s
  1   1.5   "a"
  1   2     "b"
  2   3     "a"
  2   4.25  "a"
  2   .     "b"
  .   6     "b"
end
label variable g "Group"
label define gl 1 "one" 2 "two"
label values g gl
save input, replace

use input, clear
summarize
summarize x, detail
summarize x if g == 2
tabulate g
tabulate g, missing
tabulate g s
tabulate s
tabstat x
tabstat x g, stat(mean sd min max n)
tabstat x, stat(mean sd) by(g)
capture noisily summarize x if g == 9
capture noisily tabulate g if g == 9
capture noisily tabstat x, stat(bogus)
summarize x if x < 2, detail
save expected, replace
