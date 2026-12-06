clear
input str5 city str6 num float v
  "rome"   "12"    1.5
  "oslo"   "$1,000" 2
  "rome"   ""      3
end
save input, replace

use input, clear
encode city, gen(city_n)
decode city_n, gen(city_back)
destring num, gen(num_n) ignore("$,")
tostring v, gen(v_s) force
tostring city_n, gen(cn_s)
describe
list
capture destring num, replace
destring num, replace ignore("$,")
save expected, replace
