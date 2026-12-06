# Compatibility scorecard

31 cases: 0 ready, 11 unsupported, 20 pending Stata output.

## Cases

| Case | Status |
|---|---|
| `ado_program` | pending |
| `data_aggregation` | pending |
| `data_conversion` | pending |
| `data_generate_sort` | unsupported: describe, gsort, input, save, sort, use |
| `data_merge_append` | pending |
| `data_structural` | unsupported: count, input, keep, order, save, use |
| `data_use_save` | unsupported: count, describe, input, save, use |
| `descriptive_stats` | pending |
| `display_log` | pending |
| `dta_data_missing` | unsupported: describe, input, save, use |
| `dta_labels_notes` | unsupported: notes, save, use |
| `dta_strl` | unsupported: describe, save, use |
| `dta_writer_117` | unsupported: char, describe, notes, save, use |
| `dta_writer_117_msf` | unsupported: char, describe, notes, save, use |
| `dta_writer_118` | pending |
| `dta_writer_118_msf` | pending |
| `dta_writer_119` | pending |
| `dta_writer_119_msf` | pending |
| `egen_core` | pending |
| `eval_generate` | unsupported: input, save, use |
| `example_summarize` | unsupported: input, save, summarize, use |
| `factor_variables_ts` | pending |
| `import_export_delimited` | pending |
| `labels_formats` | pending |
| `missing_sort` | unsupported: count, input, save, sort, use |
| `pkg_rowstats` | pending |
| `pkg_tabmiss` | pending |
| `pkg_winsorize` | pending |
| `regress_basic` | pending |
| `reshape_long_wide` | pending |
| `results_scalars_matrices` | pending |

## Community packages

| Package | Status |
|---|---|
| `rowstats` | pending |
| `tabmiss` | pending |
| `winsorize` | pending |

## Commands

| Command | Cases | Implemented |
|---|---|---|
| `append` | 1 | no |
| `assert` | 1 | no |
| `char` | 6 | no |
| `clear` | 24 | yes |
| `collapse` | 1 | no |
| `contract` | 1 | no |
| `count` | 5 | no |
| `decode` | 1 | no |
| `describe` | 14 | no |
| `destring` | 1 | no |
| `display` | 5 | no |
| `drop` | 1 | yes |
| `duplicates` | 1 | no |
| `egen` | 1 | no |
| `encode` | 1 | no |
| `end` | 19 | yes |
| `ereturn` | 1 | no |
| `export` | 1 | no |
| `foreach` | 2 | yes |
| `format` | 1 | no |
| `gen` | 1 | yes |
| `generate` | 9 | yes |
| `gsort` | 1 | no |
| `if` | 1 | yes |
| `import` | 1 | no |
| `input` | 19 | no |
| `keep` | 1 | no |
| `label` | 9 | yes |
| `levelsof` | 1 | no |
| `list` | 18 | yes |
| `log` | 1 | no |
| `markpos` | 1 | no |
| `marksample` | 3 | no |
| `matrix` | 1 | no |
| `merge` | 1 | no |
| `notes` | 8 | no |
| `order` | 1 | no |
| `preserve` | 1 | no |
| `program` | 4 | yes |
| `regress` | 2 | no |
| `rename` | 2 | yes |
| `replace` | 4 | yes |
| `reshape` | 1 | no |
| `restore` | 1 | no |
| `return` | 2 | no |
| `rowstats` | 1 | no |
| `save` | 28 | no |
| `scalar` | 2 | no |
| `set` | 3 | yes |
| `sort` | 3 | no |
| `summarize` | 3 | no |
| `syntax` | 4 | no |
| `tabmiss` | 1 | no |
| `tabstat` | 1 | no |
| `tabulate` | 1 | no |
| `tempname` | 1 | no |
| `tempvar` | 3 | no |
| `tostring` | 1 | no |
| `tsset` | 1 | no |
| `type` | 1 | no |
| `use` | 27 | no |
| `version` | 4 | yes |
| `winsorize` | 1 | no |
