clear
input g x w
1 1 1
1 2 2
1 4 3
1 7 1
2 3 2
2 . 5
2 6 1
2 8 4
end
preserve
collapse (mean) m=x (sum) t=x (count) n=x (sd) sd=x (median) med=x [aw=w], by(g)
list
restore
preserve
collapse (mean) m=x (sum) t=x (count) n=x (median) med=x [pw=w], by(g)
list
restore
preserve
collapse (mean) m=x (sum) t=x (count) n=x (sd) sd=x (median) med=x [fw=w], by(g)
list
restore
preserve
collapse (mean) m=x (sum) t=x (count) n=x (sd) sd=x (median) med=x [iw=w], by(g)
list
restore
preserve
collapse (mean) m=x (rawsum) r=x [weight=w]
list
restore
capture noisily collapse (sd) sd=x [pw=w], by(g)
display _rc
capture noisily collapse (semean) se=x [iw=w], by(g)
display _rc
collapse (mean) m=x (sum) t=x [pw=w], by(g)
list
