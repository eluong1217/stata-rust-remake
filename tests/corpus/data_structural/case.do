clear
input byte id float price str5 name
  1   1.5   "a"
  2   .     "b"
  3   0     "c"
  4   4.5   "d"
end
save input, replace

use input, clear
count
count if price > 1
count if price
count in 2/3
order name
order name, last
order name, before(price)
order id, after(price)
order price id, alphabetic
rename price cost
rename (id cost) (a b)
drop in 1
drop if a == 3
keep a name
keep if a > 0
drop name
save expected, replace
