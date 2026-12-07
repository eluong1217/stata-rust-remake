clear
input id t y x z b fw pw
1 1 3 1 0.5 0 1 1.5
1 2 5 2 1 0 1 1.5
1 3 6 4 0 1 1 1.5
2 1 13 2 2 0 2 0.5
2 2 12 4 1 1 2 0.5
2 3 15 3 1 1 2 0.5
2 4 14 5 0 0 2 0.5
3 1 4 6 3 1 3 2
3 2 7 5 4 1 3 2
4 1 21 8 2 1 1 1
4 2 19 7 1 0 1 1
4 3 24 9 3 1 1 1
4 4 22 6 2 0 1 1
4 5 25 10 4 1 1 1
5 1 9 3 1 0 2 3
5 2 8 2 2 1 2 3
5 3 12 5 0 0 2 3
5 4 10 4 3 1 2 3
end
save input, replace
logit b x [fw=fw]
probit b x [pw=pw]
logit b x [pw=pw], vce(cluster id)
xtset id t
xtreg y x z, fe vce(robust)
xtreg y x z [aw=pw], fe
xtreg y x z, re vce(cluster id)
areg y x z, absorb(id) vce(robust)
areg y x z [fw=fw], absorb(id) vce(cluster id)
save expected, replace
