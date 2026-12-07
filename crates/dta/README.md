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

`read_strls` continues after `read_data` and reads the `<strls>` section (GSO blocks, formats 117+)
into a `StrLs` table; older formats yield an empty table and consume nothing. `StrLs::resolve`
maps a `Value::StrL` reference to `StrL::Text` (ASCII blocks, type 130) or `StrL::Binary`
(type 129). Reference (0, 0) resolves to the empty string. Format 117 references are a 4-byte
variable and 4-byte observation; 118 stores a 2-byte variable then a 6-byte observation and 119 a
3-byte variable then a 5-byte observation, each in file byte order.
`read_characteristics` and `read_value_labels` take any `Read + Seek` and rewind it themselves. They return the
characteristics (`_dta` notes and per-variable chars) and the value label tables (`label define` entries in file
order). Tagged files locate the value labels through the `<map>` offsets; old binary files skip the data rows by
computing the row width.

`read_dta` reads a whole file into a `DtaFile` (metadata, rows, characteristics, value labels), with strL cells
resolved to `Value::Str` (text) or `Value::Binary`. `write_dta` writes a `DtaFile` as format 117, 118 or 119 in either
byte order, including value labels, characteristics, strLs (one GSO block per strL cell) and extended
missing values. Values that would not read back unchanged (out-of-range integers, overlong strings or names,
mismatched cell types) return typed errors instead of being truncated. Value-label `<lbl>` lengths count only
the table, as the spec defines; the reader follows the same layout.

Robustness: `crates/dta/tests/robustness.rs` truncates and mutates the corpus `.dta` files and feeds random bytes
to every reader, which must return errors and never panic. The libFuzzer target lives in `fuzz/` (outside the
workspace, needs nightly): `cargo +nightly fuzz run read_dta -- -max_total_time=600`.

Format 117 output (what Stata 13 reads) stores names in 33 bytes, formats in 49, labels in 81, a 4-byte observation count and a 1-byte dataset label length. Text is Latin-1, so characters above U+00FF return `DtaError::UnencodableText`, and `str#` is limited to 244 bytes. Run `cargo test -p opendo-dta --test writer regenerate_corpus_inputs -- --ignored` to rebuild the `dta_writer_*` inputs.

`read_dta_with` streams cells into a `CellSink` without building rows, and `write_dta_with` pulls cells from a `CellSource`; `read_dta` and `write_dta` keep the row-based API.
