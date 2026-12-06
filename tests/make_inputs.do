clear all
set more off
local root "`c(pwd)'"

clear
input float y float x float z
1 1 2
2 2 1
4 3 5
3 4 3
6 5 4
5 6 7
8 7 6
7 8 9
10 9 8
12 10 11
end
save "`root'/tests/corpus/regress_basic/input.dta", replace

clear
input float y float x byte g float t
2.1 1.0 1 1
3.4 2.0 2 2
2.9 1.5 3 3
4.8 3.1 1 4
5.2 2.7 2 5
4.1 3.9 3 6
6.7 4.4 1 7
7.9 5.2 2 8
6.3 4.8 3 9
8.8 6.1 1 10
9.4 5.9 2 11
8.2 6.6 3 12
end
save "`root'/tests/corpus/factor_variables_ts/input.dta", replace

clear
input byte id str8 name float score
1 "ann" 10.5
2 "bob" 20
3 "cy" 30.25
4 "dee" 40
end
save "`root'/tests/corpus/import_export_delimited/input.dta", replace
