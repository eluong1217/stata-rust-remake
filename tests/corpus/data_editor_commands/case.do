clear
set obs 3
generate price = .
generate str1 make = ""
save input, replace

replace price = 42.5 in 3
replace price = 10 in 1
replace price = . in 3
replace make = "AMC Spirit" in 3
set obs 4
generate repair = .
label variable repair "Repair record 1978"
rename repair rep78
sort price
list if price < .
save expected, replace
