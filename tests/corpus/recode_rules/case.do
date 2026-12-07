clear
input id x g
  1   1   1
  2   2   1
  3   3   2
  4   5   2
  5   9   1
  6   .   1
end
save input, replace

use input, clear
recode x (1 2 = 10) (3/5 = 20) (9/max = 30), generate(y)
capture noisily recode x (missing = 99) (1 = 0) (else = 7), generate(z)
capture noisily recode x (1 = 0) (missing = 99) (else = 7), generate(z)
recode x (1 = 100) if g == 1, generate(w)
recode x (1 = 100) if g == 1, generate(v) copyrest
recode g (1 = 5 "low") (2 = 6 "high"), generate(h) label(hl)
recode x (min/2 = 0) (nonmissing = 1), prefix(p_)
capture noisily recode x (1/3 = 1) (2/5 = 2), generate(t) test
recode x (1 = 0)
save expected, replace
