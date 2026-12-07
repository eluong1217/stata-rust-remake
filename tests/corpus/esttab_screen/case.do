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
eststo m1: regress y x
eststo m2: regress y x i.g
eststo m3: regress y i.g
eststo m4: regress y c.x#i.g
esttab
esttab m*
esttab m1 m2, se
esttab m1 m2, b(3) se(2) star(+ 0.10 * 0.05) r2
esttab m1 m2, nostar t(%9.1f) noobs
esttab m2 m3, label
esttab m2 m3, label nobaselevels mtitles("Slope" "Groups") nonumbers
esttab m2, drop(*.g) varlabels(x "Effort" _cons "Intercept")
esttab m1 m2, drop(_cons) b(%9.0fc) se(a3) title("Course models") nonotes
esttab m4, interaction(" x ")
save expected, replace
