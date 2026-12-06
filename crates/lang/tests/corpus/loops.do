foreach x in a "b c" d {
    display "[`x']"
}
forvalues i = 10(-5)0 {
    display "[`i']"
}
local i 0
while `i' < 5 {
    local ++i
    if `i' == 2 {
        continue
    }
    if `i' == 4 {
        break
    }
    display "[`i']"
}
display "[`x'] [`i']"
foreach n of numlist 1 3 to 9 {
    display "[`n']"
}
