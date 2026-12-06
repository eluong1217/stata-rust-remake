display "start"
capture error 111
display "rc after capture: " _rc
capture noisily display "noisy"
display "rc after success: " _rc
do do_runtime_child first
display "not reached"
