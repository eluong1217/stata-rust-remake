clear
input z x g
0 1.0 1
1 2.0 2
0 3.0 3
0 4.0 1
1 5.0 2
1 6.0 3
0 2.5 1
0 3.5 2
1 7.0 3
1 4.5 1
end
logit z x
margins, dydx(*)
margins, dydx(*) atmeans
margins, dydx(x) predict(xb)
logit z x i.g
margins, dydx(*)
matrix list r(table)
probit z x
margins, dydx(*)
margins, dydx(*) atmeans
probit z x i.g
margins, dydx(*)
logit z x i.g
margins, dydx(*) post
esttab
probit z x i.g
margins, dydx(*) post
esttab
