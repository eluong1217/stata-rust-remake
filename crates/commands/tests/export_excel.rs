use std::path::PathBuf;

use calamine::{open_workbook_auto, Data, Reader};
use opendo_commands::{
    register_ado, register_generation, register_labels, register_porting, register_structural,
    DataState, Registry,
};
use opendo_lang::Context;
use rust_xlsxwriter::Workbook;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Grid = Vec<Vec<Data>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_ado(&mut registry);
    register_structural(&mut registry);
    register_generation(&mut registry);
    register_labels(&mut registry);
    register_porting(&mut registry);
    registry
}

fn state(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let directory: PathBuf = std::env::temp_dir().join(format!("opendo-export-excel-{test}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory)?;
    let mut state = DataState::new();
    state.directory = Some(directory);
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), opendo_lang::StataError> {
    registry().execute(line, state, Context::default())
}

fn run_all(state: &mut DataState, lines: &[&str]) -> TestResult {
    for line in lines {
        run(state, line).map_err(|e| format!("{line}: {e:?}"))?;
    }
    Ok(())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

fn sample(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = state(test)?;
    run_all(
        &mut state,
        &[
            "set obs 3",
            "generate id = _n",
            "generate price = cond(_n == 2, ., _n * 1.5)",
            "generate str5 name = \"ab\"",
            "replace name = \"\" in 3",
            "generate grp = _n",
            "label define g 1 \"one\" 2 \"two\"",
            "label values grp g",
            "label variable price \"Unit price\"",
        ],
    )?;
    Ok(state)
}

fn path(state: &DataState, name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(state.directory.clone().ok_or("no directory")?.join(name))
}

fn sheet(state: &DataState, file: &str, name: &str) -> Result<Grid, Box<dyn std::error::Error>> {
    let mut book = open_workbook_auto(path(state, file)?)?;
    let range = book.worksheet_range(name)?;
    let (top, left) = range.start().unwrap_or((0, 0));
    let mut grid =
        vec![vec![Data::Empty; left as usize + range.width()]; top as usize + range.height()];
    for (row, col, cell) in range.cells() {
        grid[top as usize + row][left as usize + col] = cell.clone();
    }
    Ok(grid)
}

fn text(value: &str) -> Data {
    Data::String(value.to_string())
}

#[test]
fn writes_values_labels_and_blanks() -> TestResult {
    let mut state = sample("values")?;
    run(&mut state, "export excel using out.xlsx")?;
    assert!(state.output.ends_with("file out.xlsx saved\n"));
    let grid = sheet(&state, "out.xlsx", "Sheet1")?;
    assert_eq!(
        grid,
        vec![
            vec![Data::Float(1.0), Data::Float(1.5), text("ab"), text("one")],
            vec![Data::Float(2.0), Data::Empty, text("ab"), text("two")],
            vec![Data::Float(3.0), Data::Float(4.5), Data::Empty, text("3")],
        ]
    );
    Ok(())
}

#[test]
fn nolabel_writes_codes() -> TestResult {
    let mut state = sample("nolabel")?;
    run(&mut state, "export excel grp using out.xlsx, nolabel")?;
    let grid = sheet(&state, "out.xlsx", "Sheet1")?;
    assert_eq!(
        grid,
        vec![
            vec![Data::Float(1.0)],
            vec![Data::Float(2.0)],
            vec![Data::Float(3.0)]
        ]
    );
    Ok(())
}

#[test]
fn firstrow_variables_and_varlabels() -> TestResult {
    let mut state = sample("firstrow")?;
    run(
        &mut state,
        "export excel price id using a.xlsx, firstrow(variables)",
    )?;
    let grid = sheet(&state, "a.xlsx", "Sheet1")?;
    assert_eq!(grid[0], vec![text("price"), text("id")]);
    assert_eq!(grid[1], vec![Data::Float(1.5), Data::Float(1.0)]);
    run(
        &mut state,
        "export excel price id using b.xlsx, firstrow(varlabels)",
    )?;
    let grid = sheet(&state, "b.xlsx", "Sheet1")?;
    assert_eq!(grid[0], vec![text("Unit price"), text("id")]);
    assert_eq!(grid.len(), 4);
    assert_eq!(
        rc(&mut state, "export excel id using c.xlsx, firstrow(bogus)"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export excel id using c.xlsx, firstrow"),
        Some(198)
    );
    Ok(())
}

#[test]
fn cell_offset() -> TestResult {
    let mut state = sample("cell")?;
    run(
        &mut state,
        "export excel id name using o.xlsx, cell(C3) firstrow(variables)",
    )?;
    let grid = sheet(&state, "o.xlsx", "Sheet1")?;
    assert_eq!(grid.len(), 6);
    assert_eq!(grid[2][2..], [text("id"), text("name")]);
    assert_eq!(grid[3][2..], [Data::Float(1.0), text("ab")]);
    assert!(grid[0].iter().all(|cell| *cell == Data::Empty));
    assert_eq!(
        rc(&mut state, "export excel id using p.xlsx, cell(3C)"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export excel id using p.xlsx, cell(A0)"),
        Some(198)
    );
    Ok(())
}

#[test]
fn if_in_and_varlist() -> TestResult {
    let mut state = sample("select")?;
    run(&mut state, "export excel id using s.xlsx if id > 1")?;
    let grid = sheet(&state, "s.xlsx", "Sheet1")?;
    assert_eq!(grid, vec![vec![Data::Float(2.0)], vec![Data::Float(3.0)]]);
    assert_eq!(
        rc(&mut state, "export excel nosuch using t.xlsx"),
        Some(111)
    );
    Ok(())
}

#[test]
fn replace_versus_r602() -> TestResult {
    let mut state = sample("replace")?;
    run(&mut state, "export excel id using r.xlsx")?;
    assert_eq!(rc(&mut state, "export excel id using r.xlsx"), Some(602));
    run(&mut state, "export excel name using r.xlsx, replace")?;
    let mut book = open_workbook_auto(path(&state, "r.xlsx")?)?;
    assert_eq!(book.sheet_names(), ["Sheet1"]);
    let range = book.worksheet_range("Sheet1")?;
    assert_eq!(range.get_value((0, 0)), Some(&text("ab")));
    Ok(())
}

#[test]
fn sheet_option_names_new_sheet() -> TestResult {
    let mut state = sample("sheetname")?;
    run(
        &mut state,
        "export excel id using n.xlsx, sheet(\"Data 1\")",
    )?;
    let grid = sheet(&state, "n.xlsx", "Data 1")?;
    assert_eq!(grid.len(), 3);
    assert_eq!(
        rc(
            &mut state,
            "export excel id using n.xlsx, sheet(\"Data 1\")"
        ),
        Some(602)
    );
    run(&mut state, "export excel id using n.xlsx, sheet(\"Other\")")?;
    let book = open_workbook_auto(path(&state, "n.xlsx")?)?;
    assert_eq!(book.sheet_names(), ["Data 1", "Other"]);
    assert_eq!(
        rc(&mut state, "export excel id using q.xlsx, sheet(\"a/b\")"),
        Some(198)
    );
    Ok(())
}

#[test]
fn sheet_modify_and_replace_keep_other_sheets() -> TestResult {
    let mut state = sample("modify")?;
    let file = path(&state, "m.xlsx")?;
    let mut book = Workbook::new();
    let first = book.add_worksheet();
    first.set_name("Keep")?;
    first.write_string(0, 0, "hello")?;
    first.write_number(1, 0, 7.0)?;
    let second = book.add_worksheet();
    second.set_name("Target")?;
    second.write_string(0, 0, "old")?;
    second.write_string(0, 5, "far")?;
    book.save(&file)?;

    run(
        &mut state,
        "export excel id using m.xlsx, sheet(\"Target\", modify) cell(B2)",
    )?;
    let opened = open_workbook_auto(&file)?;
    assert_eq!(opened.sheet_names(), ["Keep", "Target"]);
    let keep = sheet(&state, "m.xlsx", "Keep")?;
    assert_eq!(keep, vec![vec![text("hello")], vec![Data::Float(7.0)]]);
    let target = sheet(&state, "m.xlsx", "Target")?;
    assert_eq!(target[0][0], text("old"));
    assert_eq!(target[0][5], text("far"));
    assert_eq!(target[1][1], Data::Float(1.0));
    assert_eq!(target[3][1], Data::Float(3.0));

    run(
        &mut state,
        "export excel name using m.xlsx, sheet(\"Target\", replace)",
    )?;
    let target = sheet(&state, "m.xlsx", "Target")?;
    assert_eq!(target, vec![vec![text("ab")], vec![text("ab")]]);
    let keep = sheet(&state, "m.xlsx", "Keep")?;
    assert_eq!(keep[0][0], text("hello"));

    run(
        &mut state,
        "export excel id using m.xlsx, sheet(\"Added\", modify)",
    )?;
    let opened = open_workbook_auto(&file)?;
    assert_eq!(opened.sheet_names(), ["Keep", "Target", "Added"]);
    Ok(())
}

#[test]
fn sheet_modify_creates_missing_file() -> TestResult {
    let mut state = sample("modify_new")?;
    run(
        &mut state,
        "export excel id using fresh.xlsx, sheet(s1, modify)",
    )?;
    assert_eq!(sheet(&state, "fresh.xlsx", "s1")?.len(), 3);
    Ok(())
}

#[test]
fn dates_use_display_format() -> TestResult {
    let mut state = state("dates")?;
    run_all(
        &mut state,
        &[
            "set obs 2",
            "generate d = 0",
            "replace d = 21915 in 2",
            "format d %td",
        ],
    )?;
    run(&mut state, "export excel d using d.xlsx")?;
    let mut book = open_workbook_auto(path(&state, "d.xlsx")?)?;
    let range = book.worksheet_range("Sheet1")?;
    let serials: Vec<Option<f64>> = range
        .rows()
        .map(|row| match &row[0] {
            Data::DateTime(stamp) if stamp.is_datetime() => Some(stamp.as_f64()),
            _ => None,
        })
        .collect();
    assert_eq!(serials, [Some(21916.0), Some(43831.0)]);
    Ok(())
}

#[test]
fn bare_extension_and_errors() -> TestResult {
    let mut state = sample("misc")?;
    run(&mut state, "export excel id using noext")?;
    assert!(path(&state, "noext.xlsx")?.exists());
    assert_eq!(rc(&mut state, "export excel id using x.xls"), Some(198));
    assert_eq!(
        rc(&mut state, "export excel id using y.xlsx, bogus"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export excel id using y.xlsx, keepcellfmt"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export excel id using y.xlsx if id > 5"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export excel id using nodir/z.xlsx"),
        Some(602)
    );
    Ok(())
}
