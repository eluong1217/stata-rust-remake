clear
input byte g float x str3 s
  2   1   "b"
  1   2   "a"
  2   .   "b"
  1   4   "a"
  2   5   "c"
end
save input, replace

use input, clear
duplicates report g
duplicates tag g, gen(d)
duplicates report s
preserve
duplicates drop g, force
restore
collapse (mean) m=x (sum) t=x (count) n=x (median) med=x (sd) sd=x (first) f=s, by(g)
list
contract n, freq(k) percent(p)
save expected, replace
