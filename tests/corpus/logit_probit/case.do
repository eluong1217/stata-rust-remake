clear
input y x g
0 0.5 1
0 1.2 1
1 2.0 1
0 2.2 2
0 3.1 2
1 3.3 2
0 4.0 3
1 4.8 3
1 5.5 3
1 6.1 4
0 6.5 4
1 7.0 4
1 .   4
end
logit y x
predict p
predict idx, xb
test x
lincom _cons + 2*x
probit y x
predict pp
logit y x, vce(robust)
probit y x, vce(cluster g)
logit y x, noconstant
save expected, replace
