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
capture erase esttab_t.tex
capture erase esttab_b.tex
capture erase esttab_f.tex
capture erase esttab_t.rtf
capture erase esttab_t.csv
esttab m1 m2 using esttab_t.tex, replace
type esttab_t.tex
esttab m1 m2 using esttab_b.tex, booktabs replace title("Models")
type esttab_b.tex
esttab m1 m2 using esttab_f.tex, booktabs fragment replace
type esttab_f.tex
esttab m1 m2 using esttab_t.rtf, replace
type esttab_t.rtf
esttab m1 m2 using esttab_t.csv, replace
type esttab_t.csv
capture noisily esttab m1 m2 using esttab_t.csv
esttab m1 using esttab_t.csv, append
estpost summarize y x
esttab using esttab_t.tex, cells(mean sd) replace
type esttab_t.tex
save expected, replace
