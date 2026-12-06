sysuse auto, clear
summarize price mpg if foreign == 1 in 1/50 [aw=weight], detail
generate ratio = price[_n-1] / (mpg + 1) if !missing(rep78)
gen str20 label = "a, if b in c" in 1/5
list make price in 1/5 if price > 4000, noobs sep(0)
by foreign, sort: summarize price
bysort foreign (mpg): generate rank = _n
capture noisily quietly regress price mpg weight [fweight=rep78], vce(robust)
qui: tabulate rep78 if inlist(rep78, 3, 4), missing
display in red `"compound, "quoted" text"'
