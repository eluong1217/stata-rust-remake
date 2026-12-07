clear
input byte g float x double y
  1   1   10
  1   2   .
  1   2   20
  2   .   30
  2   5   30
  2   6   40
  2   9   50
end
save input, replace

use input, clear
egen z = std(x)
egen z2 = std(x), mean(10) std(2)
capture noisily egen zg = std(x), by(g)
egen p10 = pctile(y), p(10)
egen p25 = pctile(y), p(25)
egen p90 = pctile(y), p(90)
egen med = median(x)
egen pg = pctile(y), p(25) by(g)
egen mg = median(x), by(g)
capture noisily egen bad = pctile(x), p(0)
capture noisily egen bad = pctile(x), p(100)
describe
list
save expected, replace
