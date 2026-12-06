import delimited using {CSV}, clear
save {DTA}, replace
clear
use {DTA}
regress y x
logit d x
