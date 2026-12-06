clear
input id t y x z
1 1 3 1 0.5
1 2 5 2 1
1 3 6 4 0
2 1 13 2 2
2 2 12 4 1
2 3 15 3 1
2 4 14 5 0
3 1 4 6 3
3 2 7 5 4
4 1 21 8 2
4 2 19 7 1
4 3 24 9 3
4 4 22 6 2
4 5 25 10 4
5 1 9 3 1
5 2 8 2 2
5 3 12 5 0
5 4 10 4 3
end
save input, replace
xtset id t
xtreg y x z, fe
xtreg y x z, re
xtreg y x z
areg y x z, absorb(id)
save expected, replace
