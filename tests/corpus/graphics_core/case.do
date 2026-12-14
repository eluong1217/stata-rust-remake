clear
capture noisily graph export g_nograph.png
display _rc
set obs 10
generate x = _n
generate y = x^2
generate z = sqrt(x)
scatter y x
graph export g_a.png, replace width(300)
capture noisily graph export g_a.png
display _rc
line y x
line y z x, name(g1)
capture noisily scatter y x, name(g1)
display _rc
scatter y x, name(g1, replace)
scatter y x if x > 3
graph export g_b.png, replace
capture noisily graph export g_b.xyz
display _rc
capture noisily graph export g_b.png, replace width(7)
display _rc
capture noisily scatter y
display _rc
capture noisily scatter y nosuch
display _rc
capture noisily graph drop nosuch
display _rc
graph drop _all
capture noisily graph export g_c.png
display _rc
capture noisily graph foo
display _rc
erase g_a.png
erase g_b.png
save expected, replace
