clear
input byte id float x
1 1
2 2
3 3
4 4
5 100
end
capture program drop winsorize
program define winsorize, rclass
    version 13
    syntax varname [if] [in], GENerate(name) [Cut(real 4)]
    marksample touse
    tempvar capped
    quietly generate double `capped' = `varlist' if `touse'
    quietly replace `capped' = min(`capped', `cut') if `touse'
    quietly generate double `generate' = `capped'
    quietly summarize `generate' if `touse'
    return scalar mean = r(mean)
    return scalar N = r(N)
end
winsorize x, gen(xw) cut(4)
return list
list
winsorize x if id < 4, gen(xw2)
display r(mean)
