clear
input byte id byte grp
1 1
2 2
3 1
4 2
end
label define grp 1 "alpha" 2 "beta"
label values grp grp
save input, replace

use input, clear
numlabel grp, add
tabulate grp
numlabel grp, add
label list grp
numlabel grp, remove
tabulate grp
numlabel, add mask("#) ")
tabulate grp
numlabel _all, remove mask("#) ")
label list grp
capture numlabel nolbl, add
display _rc
save expected, replace
