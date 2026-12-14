use std::path::PathBuf;

use opendo_commands::{register_porting, register_structural, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Context};
use rust_xlsxwriter::Workbook;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &state.data)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

fn texts(state: &DataState, name: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &state.data)? {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err("numeric".into()),
    }
}

const FIXED: &str = "101ann lee 2.5\n102   bo    \n103cy d    7\n";

#[test]
fn infix_reads_fixed_columns() -> TestResult {
    let mut state = state("infix")?;
    write(&state, "f.dat", FIXED)?;
    run(
        &mut state,
        "infix int id 1-3 str name 4-10 x 11-14 using f.dat, clear",
    )?;
    assert_eq!(state.output, "(3 observations read)\n");
    assert_eq!(
        numbers(&state, "id")?,
        [Some(101.0), Some(102.0), Some(103.0)]
    );
    assert_eq!(texts(&state, "name")?, ["ann lee", "bo", "cy d"]);
    assert_eq!(numbers(&state, "x")?, [Some(2.5), None, Some(7.0)]);
    assert_eq!(state.data.variable("id")?.storage_type(), StorageType::Int);
    assert_eq!(
        state.data.variable("name")?.storage_type(),
        StorageType::Str(7)
    );
    assert_eq!(state.data.variable("x")?.storage_type(), StorageType::Float);
    Ok(())
}

#[test]
fn infix_selection_lines_and_clear() -> TestResult {
    let mut state = state("infix_select")?;
    write(&state, "f.dat", FIXED)?;
    run(&mut state, "infix id 1-3 x 11-14 using f.dat in 2/3, clear")?;
    assert_eq!(numbers(&state, "id")?, [Some(102.0), Some(103.0)]);
    assert_eq!(rc(&mut state, "infix id 1-3 using f.dat"), Some(18));
    run(
        &mut state,
        "infix id 1-3 x 11-14 using f.dat if id != 102, clear",
    )?;
    assert_eq!(numbers(&state, "id")?, [Some(101.0), Some(103.0)]);
    run(
        &mut state,
        "infix 3 lines id 1-3 2: str2 b 7-8 3: c 1 using f.dat, clear",
    )?;
    assert_eq!(numbers(&state, "id")?, [Some(101.0)]);
    assert_eq!(texts(&state, "b")?, ["bo"]);
    assert_eq!(numbers(&state, "c")?, [Some(1.0)]);
    assert_eq!(
        rc(&mut state, "infix #lines 2 id 1-3 using f.dat, clear"),
        Some(198)
    );
    Ok(())
}

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_porting(&mut registry);
    registry
}

fn state(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let directory: PathBuf = std::env::temp_dir().join(format!("opendo-porting-{test}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory)?;
    let mut state = DataState::new();
    state.directory = Some(directory);
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), opendo_lang::StataError> {
    registry().execute(line, state, Context::default())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

fn write(state: &DataState, name: &str, text: &str) -> TestResult {
    let directory = state.directory.clone().ok_or("no directory")?;
    std::fs::write(directory.join(name), text)?;
    Ok(())
}

fn read(state: &DataState, name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let directory = state.directory.clone().ok_or("no directory")?;
    Ok(std::fs::read_to_string(directory.join(name))?)
}

#[test]
fn import_delimited_infers_types_and_lowercases() -> TestResult {
    let mut state = state("delimited")?;
    write(
        &state,
        "a.csv",
        "ID,Name,Price\n1,ann,1.5\n2,bob,\n3,\"c,d\",2\n",
    )?;
    run(&mut state, "import delimited using a.csv, clear")?;
    assert_eq!(state.output, "(3 vars, 3 obs)\n");
    let names: Vec<&str> = state.data.variable_names().collect();
    assert_eq!(names, ["id", "name", "price"]);
    assert_eq!(state.data.variable("id")?.storage_type(), StorageType::Byte);
    assert_eq!(
        state.data.variable("name")?.storage_type(),
        StorageType::Str(3)
    );
    assert_eq!(
        state.data.variable("price")?.storage_type(),
        StorageType::Float
    );
    Ok(())
}

#[test]
fn import_delimited_options() -> TestResult {
    let mut state = state("options")?;
    write(&state, "b.txt", "A;B\n1;2\n")?;
    run(
        &mut state,
        "import delimited using b.txt, delimiters(\";\") case(preserve) clear",
    )?;
    let names: Vec<&str> = state.data.variable_names().collect();
    assert_eq!(names, ["A", "B"]);
    run(
        &mut state,
        "import delimited using b.txt, delimiters(\";\") varnames(nonames) clear",
    )?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(state.data.n_vars(), 2);
    Ok(())
}

#[test]
fn import_errors() -> TestResult {
    let mut state = state("errors")?;
    assert_eq!(
        rc(&mut state, "import delimited using nothere.csv, clear"),
        Some(601)
    );
    assert_eq!(rc(&mut state, "import foo using x"), Some(198));
    write(&state, "a.csv", "x\n1\n")?;
    run(&mut state, "import delimited using a.csv, clear")?;
    state.changed = true;
    assert_eq!(rc(&mut state, "import delimited using a.csv"), Some(4));
    assert_eq!(rc(&mut state, "import delimited using a.csv, clear"), None);
    Ok(())
}

#[test]
fn export_delimited_round_trip() -> TestResult {
    let mut state = state("export")?;
    write(&state, "a.csv", "id,x,s\n1,1.5,a\n2,,b\n3,2.5,c\n")?;
    run(&mut state, "import delimited using a.csv, clear")?;
    state.output.clear();
    run(&mut state, "export delimited using out.csv")?;
    assert_eq!(state.output, "file out.csv saved\n");
    assert_eq!(read(&state, "out.csv")?, "id,x,s\n1,1.5,a\n2,,b\n3,2.5,c\n");
    assert_eq!(rc(&mut state, "export delimited using out.csv"), Some(602));
    run(
        &mut state,
        "export delimited id s using out.csv if id > 1, replace delimiter(\";\") novarnames",
    )?;
    assert_eq!(read(&state, "out.csv")?, "2;b\n3;c\n");
    Ok(())
}

#[test]
fn import_excel_reads_sheet() -> TestResult {
    let mut state = state("excel")?;
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.write_string(0, 0, "Id")?;
    sheet.write_string(0, 1, "Label")?;
    sheet.write_number(1, 0, 1.0)?;
    sheet.write_string(1, 1, "x")?;
    sheet.write_number(2, 0, 2.5)?;
    sheet.write_string(2, 1, "y")?;
    let directory = state.directory.clone().ok_or("no directory")?;
    book.save(directory.join("book.xlsx"))?;
    run(&mut state, "import excel using book.xlsx, firstrow clear")?;
    let names: Vec<&str> = state.data.variable_names().collect();
    assert_eq!(names, ["Id", "Label"]);
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(
        state.data.variable("Id")?.storage_type(),
        StorageType::Float
    );
    run(&mut state, "import excel using book.xlsx, clear")?;
    let names: Vec<&str> = state.data.variable_names().collect();
    assert_eq!(names, ["A", "B"]);
    assert_eq!(state.data.n_obs(), 3);
    assert_eq!(
        rc(&mut state, "import excel using nope.xlsx, clear"),
        Some(601)
    );
    assert_eq!(
        rc(
            &mut state,
            "import excel using book.xlsx, sheet(\"zzz\") clear"
        ),
        Some(601)
    );
    Ok(())
}

fn copy_fixture(state: &DataState, name: &str) -> TestResult {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../data/tests/fixtures")
        .join(name);
    let directory = state.directory.clone().ok_or("no directory")?;
    std::fs::copy(source, directory.join(name))?;
    Ok(())
}

#[test]
fn import_spss_reads_sav_and_zsav() -> TestResult {
    let mut state = state("spss")?;
    copy_fixture(&state, "sample.sav")?;
    copy_fixture(&state, "sample.zsav")?;
    run(&mut state, "import spss using sample.sav, clear")?;
    assert_eq!(state.data.n_obs(), 4);
    assert_eq!(state.data.n_vars(), 6);
    assert_eq!(numbers(&state, "score")?[2], Some(3.25));
    assert_eq!(texts(&state, "name")?[3], "delta");
    assert_eq!(state.data.variable("sex")?.value_label(), Some("sex"));
    assert_eq!(rc(&mut state, "import spss using sample.zsav"), Some(4));
    run(
        &mut state,
        "import spss using sample.zsav, clear case(upper)",
    )?;
    assert!(state.data.has_variable("SCORE"));
    assert_eq!(
        rc(&mut state, "import spss using nope.sav, clear"),
        Some(601)
    );
    assert_eq!(
        rc(&mut state, "import spss using sample.sav, clear bogus"),
        Some(198)
    );
    Ok(())
}

#[test]
fn import_sas_reads_plain_and_compressed() -> TestResult {
    let mut state = state("sas")?;
    copy_fixture(&state, "sample.sas7bdat")?;
    copy_fixture(&state, "sample_rle.sas7bdat")?;
    for file in ["sample.sas7bdat", "sample_rle.sas7bdat"] {
        run(&mut state, &format!("import sas using {file}, clear"))?;
        assert_eq!(state.data.n_obs(), 4);
        assert_eq!(numbers(&state, "born")?[1], Some(14609.0));
        assert_eq!(state.data.variable("born")?.format(), "%td");
        assert_eq!(texts(&state, "name")?[0], "alpha");
    }
    assert_eq!(
        rc(
            &mut state,
            "import sas using sample.sas7bdat, clear case(bad)"
        ),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "import sas using sample.sas7bdat, clear bcat(nope.sas7bcat)"
        ),
        Some(601)
    );
    Ok(())
}
