clear
input byte g byte h double x
1 1 10
1 1 12
1 2 20
1 2 .
2 1 7
2 1 9
2 2 30
2 2 34
2 . 5
. 1 8
end
label define gl 1 "low" 2 "high"
label values g gl
label define hl 1 "red" 2 "green"
label values h hl
save input, replace

use input, clear
tabulate g, summarize(x)
tabulate g h, summarize(x)
tabulate g, sum(x) means
tabulate g, summarize(x) nolabel
save expected, replace
