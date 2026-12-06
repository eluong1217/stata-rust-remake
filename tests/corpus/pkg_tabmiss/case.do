clear
input byte g float x
1 1
1 .
2 .
2 .
2 5
end
capture program drop tabmiss
program define tabmiss
    version 13
    syntax varname [if] [in] [, BY(varname)]
    marksample touse, novarlist
    tempname nmiss ntot
    quietly count if `touse'
    scalar `ntot' = r(N)
    quietly count if missing(`varlist') & `touse'
    scalar `nmiss' = r(N)
    display "missing: " `nmiss' " of " `ntot'
    if "`by'" != "" {
        levelsof `by' if `touse', local(levels)
        foreach l of local levels {
            quietly count if missing(`varlist') & `by' == `l' & `touse'
            display "`by'=`l': " r(N)
        }
    }
end
tabmiss x
tabmiss x, by(g)
tabmiss x if g == 2
