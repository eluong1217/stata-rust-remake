clear
set obs 1
generate byte one = 1
display "plain"
display
display 1/3
display 22/7
display 100000/3
display 1234567.891
display 2^31
display 1e10
display .
display .a
display "rc: " _rc
display %9.2f 3.14159 "|" %-9.2f 3.14159 "|"
display %12.2fc 1234567.891
display %10.3e 12345
display %9.4g 0.5
display %9.0g 1234567.891
display %9,0g -1234
display %6.2f .
display %5s "ab" "|" %-5s "ab" "|"
display "ab" _col(6) "c"
display "abcdef" _col(3) "x"
display _skip(3) "x"
display "a" _newline "b"
display "a" _newline(2) "b"
display "a" _continue
display " b"
display as text "x" in red "y" as result 2
quietly display "hidden"
log using display_log_inner, text replace
display "inside log"
log close
type display_log_inner.log
capture log close
display _rc
capture log using display_log_inner, text
display _rc
capture log close
save expected, replace
