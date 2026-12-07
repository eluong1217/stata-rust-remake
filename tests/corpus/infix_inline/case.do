clear
infix int id 1-3 str name 4-10 x 11-15 using fixed.dat
describe
list
capture noisily infix id 1-3 using fixed.dat
infix id 1-3 str8 name 4-10 using fixed.dat in 2/3, clear
list
infix id 1-3 x 11-15 using fixed.dat if x < 5, clear
list
infix #lines 2 id 1-3 2: str2 b 7-8 using fixed.dat, clear
describe
list
save expected, replace
