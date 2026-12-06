clear
input byte id float a float b float c
1 1 2 3
2 4 . 6
3 . . .
end
capture program drop rowstats
program define rowstats
    version 13
    syntax varlist(numeric min=2), Prefix(name)
    tempvar n total
    quietly generate double `total' = 0
    quietly generate byte `n' = 0
    foreach v of local varlist {
        quietly replace `total' = `total' + `v' if !missing(`v')
        quietly replace `n' = `n' + 1 if !missing(`v')
    }
    quietly generate double `prefix'_mean = `total' / `n' if `n' > 0
    quietly generate byte `prefix'_n = `n'
end
rowstats a b c, prefix(r)
list
capture rowstats a, prefix(r)
display _rc
