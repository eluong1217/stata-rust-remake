clear
input y x g
1 1 1
3 2 1
2 3 1
5 4 2
4 5 2
7 6 2
6 7 2
9 8.5 3
end
ssc install estout, replace
eststo clear
eststo m1: regress y x
eststo m2, title("Second model"): regress x y
quietly regress y x
eststo
eststo
estimates restore m1
eststo clear
estpost summarize y x
ereturn list
matrix list e(mean)
estpost tabstat y x, statistics(mean sd) columns(statistics)
ereturn list
matrix list e(sd)
estpost tabstat y x, statistics(mean sd) columns(variables)
matrix list e(y)
estpost tabulate g
ereturn list
matrix list e(b)
matrix list e(pct)
tabstat y x, statistics(mean sd) columns(statistics)
tabstat y x, statistics(mean sd) c(v)
save expected, replace
