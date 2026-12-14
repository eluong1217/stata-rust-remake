clear
import spss using ../../../crates/data/tests/fixtures/sample.sav
describe
list
label list
import spss using ../../../crates/data/tests/fixtures/sample.zsav, clear case(upper)
list
import sas using ../../../crates/data/tests/fixtures/sample.sas7bdat, clear
describe
list
import sas using ../../../crates/data/tests/fixtures/sample_rle.sas7bdat, clear
list
capture noisily import sas using nope.sas7bdat, clear
display _rc
capture noisily import spss using nope.sav, clear
display _rc
save expected, replace
