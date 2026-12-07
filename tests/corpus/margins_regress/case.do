clear
input y x g
2.0 1.0 1
4.1 2.0 2
5.3 3.0 3
4.0 4.0 1
6.2 5.0 2
9.1 6.0 3
7.7 2.5 1
8.0 3.5 2
12.5 7.0 3
6.4 4.5 1
end
regress y x
margins, dydx(x)
margins, dydx(*) atmeans
regress y c.x##c.x
margins, dydx(x)
margins, dydx(x) atmeans
regress y x i.g
margins, dydx(*)
matrix list r(b)
matrix list r(table)
regress y c.x##i.g
margins, dydx(*)
margins, dydx(x) level(90)
regress y x i.g
margins, dydx(*) post
esttab
