clear
input byte g float x double y str1 s
  2   1   10   "a"
  1   2   .    "b"
  2   .   .    "a"
  1   6   20   "b"
  2   5   30   "a"
end
save input, replace

use input, clear
egen m = mean(x)
egen t = total(x)
egen n = count(x)
egen hi = max(x)
egen lo = min(x)
egen s1 = sd(x)
egen gm = mean(x), by(g)
egen gs = sd(y), by(g)
egen k = group(s g)
egen k2 = group(x)
egen k3 = group(x), missing
egen first = tag(g)
egen rm = rowmean(x y)
egen rt = rowtotal(x y)
egen rt2 = rowtotal(x y), missing
egen im = mean(x) if g == 2
sort g
by g: egen bt = total(y)
bysort s: egen bc = count(x)
capture noisily egen bad = bogus(x)
capture noisily egen x = mean(y)
describe
list
save expected, replace
