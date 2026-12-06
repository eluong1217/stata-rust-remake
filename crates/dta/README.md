# opendo-dta

Reader for Stata `.dta` files, written from StataCorp's published format specification.

Current scope: `read_header` detects the format release (113, 114, 115, 117, 118, 119), byte order,
and layout (old binary for 113-115, tagged for 117+), and reads the variable count, observation
count, and raw dataset label and timestamp bytes. Other releases return `DtaError::UnsupportedRelease`.

`read_metadata` continues past the header and reads variable types, names, sort order, display
formats, value label names and variable labels, plus the decoded dataset label and timestamp.
Reading stops before the characteristics (tagged files) or expansion fields (old binary files).

`read_data` continues from there: it skips characteristics or expansion fields and returns one
`Vec<Value>` per observation. Numeric values decode to `Value::Number` or `Value::Missing` (`.` and
`.a`-`.z`, from the spec's per-type sentinels); `str#` decodes to `Value::Str`; strL cells are kept as
the raw 8-byte `Value::StrL` reference for the strL reader.

`read_characteristics` and `read_value_labels` take any `Read + Seek` and rewind it themselves. They return the
characteristics (`_dta` notes and per-variable chars) and the value label tables (`label define` entries in file
order). Tagged files locate the value labels through the `<map>` offsets; old binary files skip the data rows by
computing the row width.
