# Compatibility scorecard

16 cases: 0 ready, 11 unsupported, 5 pending Stata output.

## Cases

| Case | Status |
|---|---|
| `data_generate_sort` | unsupported: describe, generate, gsort, input, list, save, sort, use |
| `data_structural` | unsupported: count, drop, input, keep, order, save, use |
| `data_use_save` | unsupported: count, describe, generate, input, save, use |
| `display_log` | pending |
| `dta_data_missing` | unsupported: describe, input, list, save, use |
| `dta_labels_notes` | unsupported: gen, label, notes, save, use |
| `dta_strl` | unsupported: describe, generate, list, save, use |
| `dta_writer_117` | unsupported: char, describe, label, list, notes, save, use |
| `dta_writer_117_msf` | unsupported: char, describe, label, list, notes, save, use |
| `dta_writer_118` | pending |
| `dta_writer_118_msf` | pending |
| `dta_writer_119` | pending |
| `dta_writer_119_msf` | pending |
| `eval_generate` | unsupported: generate, input, save, use |
| `example_summarize` | unsupported: input, save, summarize, use |
| `missing_sort` | unsupported: count, input, list, save, sort, use |

## Commands

| Command | Cases | Implemented |
|---|---|---|
| `char` | 6 | no |
| `clear` | 10 | yes |
| `count` | 3 | no |
| `describe` | 10 | no |
| `display` | 1 | no |
| `drop` | 1 | no |
| `end` | 7 | yes |
| `gen` | 1 | no |
| `generate` | 5 | no |
| `gsort` | 1 | no |
| `input` | 7 | no |
| `keep` | 1 | no |
| `label` | 7 | no |
| `list` | 10 | no |
| `log` | 1 | no |
| `notes` | 7 | no |
| `order` | 1 | no |
| `rename` | 1 | yes |
| `replace` | 2 | yes |
| `save` | 16 | no |
| `set` | 3 | yes |
| `sort` | 2 | no |
| `summarize` | 1 | no |
| `type` | 1 | no |
| `use` | 15 | no |
