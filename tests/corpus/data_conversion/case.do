clear
input float v str5 city str6 num
  1.5   "rome"   "12"
  2   "oslo"   "$1,000"
  3   "rome"   ""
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
