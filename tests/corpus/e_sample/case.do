clear
input g y x
1 2 1
1 4 2
1 5 3
2 4 4
2 5 .
2 9 6
1 . 7
1 8 9
end
regress y x if g == 1
generate s = e(sample)
list
predict r if e(sample), residuals
list
sort x
display e(N)
summarize s
generate s2 = e(sample)
count if s != s2
estimates store m1
regress y x if g == 2
generate s3 = e(sample)
estimates restore m1
generate s4 = e(sample)
list s s3 s4
ereturn clear
generate s5 = e(sample)
summarize s5
