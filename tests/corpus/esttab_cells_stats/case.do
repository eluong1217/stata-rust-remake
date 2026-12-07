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
8 9 3
11 9.5 3
end
label variable y "Outcome"
label variable x "Hours worked"
label define glab 1 Low 2 Mid 3 High
label values g glab
ssc install estout, replace
eststo clear
estpost summarize y x
esttab, cells(mean(fmt(2)) sd(fmt(2) par([ ])))
esttab, cells("mean sd") nonumbers
esttab, cells(mean sd count) collabels(none)
esttab, cells(mean sd) collabels("Avg" "Spread")
estpost tabulate g
esttab, cells("b pct(fmt(1))") noobs
eststo m1: regress y x
eststo m2: regress y x i.g
esttab m1 m2, stats(N r2, labels("Obs" "R2") fmt(0 3))
esttab m1 m2, cells(b(star fmt(3)) p(par fmt(3))) stats(N r2_a, fmt(0 4))
esttab m1 m2, cells("b(fmt(2)) se(fmt(2))") nonumbers
save expected, replace
