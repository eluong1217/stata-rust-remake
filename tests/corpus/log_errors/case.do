clear
capture noisily log close
display _rc
log using log_errors_inner, text replace
log close
capture noisily log using log_errors_inner, text
display _rc
capture noisily log using log_errors_inner, text replace
capture noisily log using log_errors_inner2, text replace
display _rc
log close
erase log_errors_inner.log
erase log_errors_inner2.log
set obs 1
save expected, replace
