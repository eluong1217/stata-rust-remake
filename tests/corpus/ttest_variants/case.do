clear
input id g h x y
1 0 0 12 14
2 0 1 15 15
3 0 2 11 16
4 0 0 14 19
5 0 1 18 17
6 1 2 20 22
7 1 0 17 21
8 1 1 22 20
9 1 2 19 25
10 1 0 25 27
11 1 1 21 .
12 1 2 . 24
end
save input, replace
ttest x == 15
ttest x, by(g)
return list
ttest x, by(g) unequal
return list
ttest x, by(g) welch
return list
ttest x == y
return list
ttest x == y, unpaired
ttest x == y, unpaired unequal
ttest x == 15, level(90)
return list
capture noisily ttest x, by(h)
display _rc
