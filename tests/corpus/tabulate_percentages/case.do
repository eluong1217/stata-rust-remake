clear
input byte a byte b
1 1
1 2
1 3
1 3
2 1
2 1
2 2
2 3
2 3
2 3
end
label define al 1 "low" 2 "high"
label values a al
label define bl 1 "red" 2 "green" 3 "blue"
label values b bl
save input, replace

use input, clear
tabulate a b, column
tabulate a b, row
tabulate a b, cell
tabulate a b, row column cell
tabulate a b, column nofreq
save expected, replace
