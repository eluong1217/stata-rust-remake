# opendo-dta

Reader for Stata `.dta` files, written from StataCorp's published format specification.

Current scope: `read_header` detects the format release (113, 114, 115, 117, 118, 119), byte order,
and layout (old binary for 113-115, tagged for 117+), and reads the variable count, observation
count, and raw dataset label and timestamp bytes. Other releases return `DtaError::UnsupportedRelease`.
