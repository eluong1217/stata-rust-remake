clear
input byte id float x
1 5
2 -2
3 .
4 3
end
save input, replace

use input, clear
capture program drop markpos
program define markpos
    version 13
    syntax varname [if] [in], GENerate(name) [Cutoff(real 0)]
    marksample touse
    tempvar flag
    quietly generate byte `flag' = `varlist' > `cutoff' if `touse'
    quietly generate byte `generate' = `flag'
end
markpos x if id > 1, gen(res)
markpos x, generate(all) cutoff(4)
capture markpos
display _rc
capture markpos x, generate(z) bogus
display _rc
capture markpos x, generate(z) cutoff(abc)
display _rc
capture program drop markpos
capture program drop markpos
display _rc
capture markpos x, generate(z)
display _rc
save expected, replace
