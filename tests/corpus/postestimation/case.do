clear
input y x z
2 1 1
4 2 0
5 3 1
4 4 0
5 5 1
9 . 1
end
regress y x
predict yhat
predict res, residuals
list y x yhat res
test x
test x = 0.6
test (x = 0.6) (_cons = 2.2)
lincom _cons + 2*x
lincom x - 0.5, level(90)
estimates store m1
regress y x z
estimates store m2
estimates restore m1
lincom x
save expected, replace
