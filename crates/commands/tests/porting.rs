use std::path::PathBuf;

use opendo_commands::{
    register_labels, register_porting, register_structural, DataState, Registry,
};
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
    register_labels(&mut registry);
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

fn names(state: &DataState) -> Vec<String> {
    state.data.variable_names().map(str::to_string).collect()
}

fn write_bytes(state: &DataState, name: &str, bytes: &[u8]) -> TestResult {
    let directory = state.directory.clone().ok_or("no directory")?;
    std::fs::write(directory.join(name), bytes)?;
    Ok(())
}

#[test]
fn rowrange_and_colrange_select_lines_and_columns() -> TestResult {
    let mut state = state("ranges")?;
    write(&state, "n.csv", "A,B,C\n1,2,3\n4,5,6\n7,8,9\n10,11,12\n")?;
    run(
        &mut state,
        "import delimited using n.csv, clear rowrange(3:4)",
    )?;
    assert_eq!(names(&state), ["a", "b", "c"]);
    assert_eq!(numbers(&state, "a")?, [Some(4.0), Some(7.0)]);
    run(
        &mut state,
        "import delimited using n.csv, clear rowrange(:3)",
    )?;
    assert_eq!(numbers(&state, "a")?, [Some(1.0), Some(4.0)]);
    run(
        &mut state,
        "import delimited using n.csv, clear rowrange(4)",
    )?;
    assert_eq!(numbers(&state, "a")?, [Some(7.0), Some(10.0)]);
    run(
        &mut state,
        "import delimited using n.csv, clear rowrange(3:4) varnames(nonames)",
    )?;
    assert_eq!(names(&state), ["v1", "v2", "v3"]);
    assert_eq!(numbers(&state, "v2")?, [Some(5.0), Some(8.0)]);
    run(
        &mut state,
        "import delimited using n.csv, clear rowrange(9:10)",
    )?;
    assert_eq!((state.data.n_vars(), state.data.n_obs()), (3, 0));
    run(
        &mut state,
        "import delimited using n.csv, clear colrange(2:3)",
    )?;
    assert_eq!(names(&state), ["b", "c"]);
    assert_eq!(state.data.n_obs(), 4);
    run(
        &mut state,
        "import delimited using n.csv, clear colrange(:2)",
    )?;
    assert_eq!(names(&state), ["a", "b"]);
    run(
        &mut state,
        "import delimited using n.csv, clear colrange(2:9)",
    )?;
    assert_eq!(names(&state), ["b", "c"]);
    run(
        &mut state,
        "import delimited using n.csv, clear colrange(5)",
    )?;
    assert_eq!((state.data.n_vars(), state.data.n_obs()), (0, 0));
    assert_eq!(
        rc(
            &mut state,
            "import delimited using n.csv, clear rowrange(4:2)"
        ),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "import delimited using n.csv, clear colrange(3:2)"
        ),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "import delimited using n.csv, clear rowrange(a:b)"
        ),
        Some(198)
    );
    Ok(())
}

#[test]
fn varnames_row_and_header_detection() -> TestResult {
    let mut state = state("varnames")?;
    write(&state, "skip.csv", "junk,junk\nid,val\n1,2\n3,4\n")?;
    run(
        &mut state,
        "import delimited using skip.csv, clear varnames(2)",
    )?;
    assert_eq!(names(&state), ["id", "val"]);
    assert_eq!(numbers(&state, "id")?, [Some(1.0), Some(3.0)]);
    assert_eq!(
        rc(
            &mut state,
            "import delimited using skip.csv, clear varnames(0)"
        ),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "import delimited using skip.csv, clear varnames(x)"
        ),
        Some(198)
    );
    write(&state, "text.csv", "p,q\nx,y\nzz,w\n")?;
    run(&mut state, "import delimited using text.csv, clear")?;
    assert_eq!(names(&state), ["v1", "v2"]);
    assert_eq!(state.data.n_obs(), 3);
    run(
        &mut state,
        "import delimited using text.csv, clear varnames(1)",
    )?;
    assert_eq!(names(&state), ["p", "q"]);
    assert_eq!(state.data.n_obs(), 2);
    write(&state, "num.csv", "1,2\n3,4\n")?;
    run(&mut state, "import delimited using num.csv, clear")?;
    assert_eq!(names(&state), ["v1", "v2"]);
    assert_eq!(state.data.n_obs(), 2);
    write(&state, "mixed.csv", "p,q\n1,y\n2,w\n")?;
    run(&mut state, "import delimited using mixed.csv, clear")?;
    assert_eq!(names(&state), ["p", "q"]);
    write(&state, "head.csv", "x,y\n")?;
    run(&mut state, "import delimited using head.csv, clear")?;
    assert_eq!((state.data.n_vars(), state.data.n_obs()), (2, 0));
    write(&state, "empty.csv", "")?;
    run(&mut state, "import delimited using empty.csv, clear")?;
    assert_eq!((state.data.n_vars(), state.data.n_obs()), (0, 0));
    Ok(())
}

#[test]
fn case_and_name_cleaning_keep_labels() -> TestResult {
    let mut state = state("names")?;
    write(
        &state,
        "nm.csv",
        "A b,a-b,,1,_x,x.y,in,A,a,Total\n1,2,3,4,5,6,7,8,9,10\n",
    )?;
    run(&mut state, "import delimited using nm.csv, clear")?;
    assert_eq!(
        names(&state),
        ["ab", "v2", "v3", "v4", "_x", "xy", "v7", "a", "v9", "total"]
    );
    assert_eq!(state.data.variable("ab")?.label(), "A b");
    assert_eq!(state.data.variable("v2")?.label(), "a-b");
    assert_eq!(state.data.variable("a")?.label(), "A");
    assert_eq!(state.data.variable("v3")?.label(), "");
    assert_eq!(state.data.variable("_x")?.label(), "");
    run(
        &mut state,
        "import delimited using nm.csv, clear case(upper)",
    )?;
    assert!(names(&state).contains(&"TOTAL".to_string()));
    assert_eq!(state.data.variable("A")?.label(), "");
    run(
        &mut state,
        "import delimited using nm.csv, clear case(preserve)",
    )?;
    assert!(names(&state).contains(&"A".to_string()));
    assert!(names(&state).contains(&"a".to_string()));
    assert_eq!(
        rc(&mut state, "import delimited using nm.csv, clear case(foo)"),
        Some(198)
    );
    Ok(())
}

#[test]
fn numeric_type_options() -> TestResult {
    let mut state = state("types")?;
    write(&state, "t.csv", "k,x,s\n00123,1.5,a\n007,2,2.5\n5,3,x\n")?;
    run(&mut state, "import delimited using t.csv, clear")?;
    assert_eq!(state.data.variable("k")?.storage_type(), StorageType::Int);
    assert_eq!(state.data.variable("x")?.storage_type(), StorageType::Float);
    run(&mut state, "import delimited using t.csv, clear asdouble")?;
    assert_eq!(
        state.data.variable("x")?.storage_type(),
        StorageType::Double
    );
    assert_eq!(state.data.variable("k")?.storage_type(), StorageType::Int);
    run(&mut state, "import delimited using t.csv, clear asfloat")?;
    assert_eq!(state.data.variable("x")?.storage_type(), StorageType::Float);
    run(
        &mut state,
        "import delimited using t.csv, clear stringcols(1)",
    )?;
    assert_eq!(texts(&state, "k")?, ["00123", "007", "5"]);
    run(
        &mut state,
        "import delimited using t.csv, clear stringcols(_all)",
    )?;
    for name in ["k", "x", "s"] {
        assert!(state.data.variable(name)?.is_string());
    }
    run(
        &mut state,
        "import delimited using t.csv, clear numericcols(3)",
    )?;
    assert_eq!(numbers(&state, "s")?, [None, Some(2.5), None]);
    assert_eq!(state.data.variable("s")?.storage_type(), StorageType::Float);
    run(
        &mut state,
        "import delimited using t.csv, clear stringcols(1/2)",
    )?;
    assert!(state.data.variable("x")?.is_string());
    assert!(state.data.variable("s")?.is_string());
    Ok(())
}

#[test]
fn delimiter_sets_collapse_and_asstring() -> TestResult {
    let mut state = state("delims")?;
    write(&state, "sp.txt", "x y  z\n1  2   3\n4  5 6\n")?;
    run(
        &mut state,
        "import delimited using sp.txt, clear delimiters(\" \", collapse)",
    )?;
    assert_eq!(names(&state), ["x", "y", "z"]);
    assert_eq!(numbers(&state, "z")?, [Some(3.0), Some(6.0)]);
    run(
        &mut state,
        "import delimited using sp.txt, clear delimiters(\" \")",
    )?;
    assert_eq!(names(&state), ["x", "y", "v3", "z", "v5", "v6"]);
    write(&state, "m.txt", "ab||cd\n1||2\n")?;
    run(
        &mut state,
        "import delimited using m.txt, clear delimiters(\"||\")",
    )?;
    assert_eq!(names(&state), ["ab", "v2", "cd"]);
    run(
        &mut state,
        "import delimited using m.txt, clear delimiters(\"||\", asstring)",
    )?;
    assert_eq!(names(&state), ["ab", "cd"]);
    write(&state, "t.txt", "x\ty\n1\t2\n")?;
    for spec in ["tab", "\"\\t\"", "whitespace"] {
        run(
            &mut state,
            &format!("import delimited using t.txt, clear delimiters({spec})"),
        )?;
        assert_eq!(names(&state), ["x", "y"]);
    }
    write(&state, "mix.txt", "x y\t z\n1 \t2\n")?;
    run(
        &mut state,
        "import delimited using mix.txt, clear delimiters(whitespace)",
    )?;
    assert_eq!(names(&state), ["x", "y", "v3", "z"]);
    run(
        &mut state,
        "import delimited using m.txt, clear delimiters(\"|\", collapse)",
    )?;
    assert_eq!(names(&state), ["ab", "cd"]);
    Ok(())
}

const QUOTED: &str = "id,txt,n\n1,\"a,b\",5\n2,\"two\nlines\",6\n3,\"say \"\"hi\"\"\",7\n";

#[test]
fn bindquote_and_stripquote() -> TestResult {
    let mut state = state("quotes")?;
    write(&state, "q.csv", QUOTED)?;
    run(
        &mut state,
        "import delimited using q.csv, clear bindquote(strict)",
    )?;
    assert_eq!(texts(&state, "txt")?, ["a,b", "two\nlines", "say \"hi\""]);
    assert_eq!(numbers(&state, "n")?, [Some(5.0), Some(6.0), Some(7.0)]);
    run(&mut state, "import delimited using q.csv, clear")?;
    assert_eq!(state.data.n_obs(), 4);
    assert_eq!(texts(&state, "txt")?[0], "a,b");
    assert_eq!(texts(&state, "txt")?[1], "two");
    run(
        &mut state,
        "import delimited using q.csv, clear bindquote(nobind)",
    )?;
    assert_eq!(state.data.n_vars(), 4);
    run(
        &mut state,
        "import delimited using q.csv, clear bindquote(strict) stripquote(no)",
    )?;
    assert_eq!(texts(&state, "txt")?[0], "\"a,b\"");
    assert_eq!(texts(&state, "txt")?[2], "\"say \"\"hi\"\"\"");
    run(
        &mut state,
        "import delimited using q.csv, clear bindquote(strict) stripquote(yes)",
    )?;
    assert_eq!(texts(&state, "txt")?[2], "say hi");
    write(
        &state,
        "odd.csv",
        "x,y,z\n1,a\"b,c\n2,\"ab\"cd,e\n3,ab\"c,d\",f\n",
    )?;
    run(&mut state, "import delimited using odd.csv, clear")?;
    assert_eq!(texts(&state, "y")?, ["a\"b,c", "ab\"cd", "ab\"c,d\""]);
    assert_eq!(
        rc(
            &mut state,
            "import delimited using q.csv, clear bindquote(x)"
        ),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "import delimited using q.csv, clear stripquote(x)"
        ),
        Some(198)
    );
    Ok(())
}

#[test]
fn encoding_decodes_latin1() -> TestResult {
    let mut state = state("encoding")?;
    write_bytes(&state, "l1.csv", b"x,y\n1,caf\xe9\n")?;
    assert_eq!(
        rc(&mut state, "import delimited using l1.csv, clear"),
        Some(198)
    );
    run(
        &mut state,
        "import delimited using l1.csv, clear encoding(latin1)",
    )?;
    assert_eq!(texts(&state, "y")?, ["caf\u{e9}"]);
    run(
        &mut state,
        "import delimited using l1.csv, clear encoding(ISO-8859-1)",
    )?;
    assert_eq!(texts(&state, "y")?, ["caf\u{e9}"]);
    write(&state, "u.csv", "x,y\n1,caf\u{e9}\n")?;
    run(
        &mut state,
        "import delimited using u.csv, clear encoding(utf-8)",
    )?;
    assert_eq!(texts(&state, "y")?, ["caf\u{e9}"]);
    assert_eq!(
        rc(
            &mut state,
            "import delimited using u.csv, clear encoding(klingon)"
        ),
        Some(198)
    );
    Ok(())
}

#[test]
fn default_extensions() -> TestResult {
    let mut state = state("extensions")?;
    write(&state, "a.csv", "x\n1\n")?;
    run(&mut state, "import delimited using a, clear")?;
    assert_eq!(
        rc(&mut state, "import delimited using nothere, clear"),
        Some(601)
    );
    run(&mut state, "export delimited using b, replace")?;
    assert_eq!(read(&state, "b.csv")?, "x\n1\n");
    Ok(())
}

#[test]
fn insheet_detects_delimiter_header_and_quotes() -> TestResult {
    let mut state = state("insheet")?;
    write(
        &state,
        "t.raw",
        "ID\tName\tScore\n1\tann\t1.5\n2\t\"b\tob\"\t2\n3\tcy\t.\n",
    )?;
    run(&mut state, "insheet using t, clear")?;
    assert_eq!(state.output, "(3 vars, 3 obs)\n");
    assert_eq!(names(&state), ["id", "name", "score"]);
    assert_eq!(state.data.variable("id")?.label(), "ID");
    assert_eq!(texts(&state, "name")?, ["ann", "b\tob", "cy"]);
    assert_eq!(
        state.data.variable("score")?.storage_type(),
        StorageType::Float
    );
    write(&state, "c.csv", "ID,Name,Score\n1,ann,1.5\n2,bob,2\n")?;
    run(&mut state, "insheet using c.csv, clear case")?;
    assert_eq!(names(&state), ["ID", "Name", "Score"]);
    run(&mut state, "insheet using c.csv, clear double")?;
    assert_eq!(
        state.data.variable("score")?.storage_type(),
        StorageType::Double
    );
    run(&mut state, "insheet using c.csv, clear nonames")?;
    assert_eq!(names(&state), ["v1", "v2", "v3"]);
    assert_eq!(state.data.n_obs(), 3);
    run(&mut state, "insheet using c.csv, clear names comma")?;
    assert_eq!(state.data.n_obs(), 2);
    write(&state, "semi.txt", "x;y\n1;2\n")?;
    run(&mut state, "insheet using semi.txt, clear delimiter(\";\")")?;
    assert_eq!(names(&state), ["x", "y"]);
    run(&mut state, "insheet using semi.txt, clear")?;
    assert_eq!(names(&state), ["v1"]);
    write(&state, "multi.csv", "x,y\n1,\"li\nne\"\n")?;
    run(&mut state, "insheet using multi.csv, clear")?;
    assert_eq!(texts(&state, "y")?, ["li ne"]);
    Ok(())
}

#[test]
fn insheet_varlist_errors_and_guards() -> TestResult {
    let mut state = state("insheet_errors")?;
    write(&state, "c.csv", "ID,Name\n1,ann\n2,bob\n")?;
    run(&mut state, "insheet p q using c.csv, clear")?;
    assert_eq!(names(&state), ["p", "q"]);
    assert_eq!(state.data.n_obs(), 2);
    assert!(state
        .output
        .contains("(note: variable names in file ignored)"));
    state.output.clear();
    run(&mut state, "insheet p q using c.csv, clear nonames")?;
    assert_eq!(state.data.n_obs(), 3);
    assert!(!state.output.contains("note"));
    assert_eq!(rc(&mut state, "insheet p using c.csv, clear"), Some(102));
    assert_eq!(
        rc(&mut state, "insheet p q r using c.csv, clear"),
        Some(103)
    );
    assert_eq!(
        rc(&mut state, "insheet using c.csv, clear tab comma"),
        Some(198)
    );
    assert_eq!(
        rc(
            &mut state,
            "insheet using c.csv, clear comma delimiter(\";\")"
        ),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "insheet using c.csv, clear delimiter(\"ab\")"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "insheet using c.csv, clear names nonames"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "insheet using nothere.csv, clear"),
        Some(601)
    );
    run(&mut state, "insheet using c.csv, clear")?;
    assert_eq!(rc(&mut state, "insheet using c.csv"), Some(18));
    write(&state, "res.csv", "in,x\n1,2\n")?;
    assert_eq!(rc(&mut state, "insheet using res.csv, clear"), Some(198));
    write(&state, "empty.csv", "")?;
    assert_eq!(rc(&mut state, "insheet using empty.csv, clear"), Some(612));
    write(&state, "text.csv", "p,q\nx,y\n")?;
    run(&mut state, "insheet using text.csv, clear")?;
    assert_eq!(names(&state), ["v1", "v2"]);
    run(&mut state, "insheet using text.csv, clear names")?;
    assert_eq!(names(&state), ["p", "q"]);
    Ok(())
}

fn labelled_state(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = state(test)?;
    write(&state, "src.csv", "id,d,s,b\n1,0.333333333333,plain,1\n2,0.5,\"has,comma\",\n3,1,\"has\"\"quote\",2\n4,1.5,x,4\n")?;
    run(&mut state, "import delimited using src.csv, clear asdouble")?;
    run(&mut state, "label define yn 1 \"one\" 2 \"two\"")?;
    run(&mut state, "label values id yn")?;
    run(&mut state, "format d %9.2f")?;
    state.output.clear();
    Ok(state)
}

#[test]
fn export_labels_and_quotes() -> TestResult {
    let mut state = labelled_state("export_labels")?;
    run(&mut state, "export delimited using o.csv, replace")?;
    assert_eq!(
        read(&state, "o.csv")?,
        "id,d,s,b\none,.333333333333,plain,1\ntwo,.5,\"has,comma\",\n3,1,\"has\"\"quote\",2\n4,1.5,x,4\n"
    );
    run(&mut state, "export delimited using o.csv, replace nolabel")?;
    assert!(read(&state, "o.csv")?.starts_with("id,d,s,b\n1,"));
    run(
        &mut state,
        "export delimited id s using o.csv, replace quote",
    )?;
    assert_eq!(
        read(&state, "o.csv")?,
        "id,s\n\"one\",\"plain\"\n\"two\",\"has,comma\"\n3,\"has\"\"quote\"\n4,\"x\"\n"
    );
    run(
        &mut state,
        "export delimited s using o.csv, replace delimiter(\"|\") novarnames",
    )?;
    assert_eq!(
        read(&state, "o.csv")?,
        "plain\nhas,comma\n\"has\"\"quote\"\nx\n"
    );
    assert_eq!(
        rc(
            &mut state,
            "export delimited using o.csv, delimiter(\"ab\")"
        ),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "export delimited foo using p.csv"),
        Some(111)
    );
    Ok(())
}

#[test]
fn export_number_precision_follows_storage_type() -> TestResult {
    let mut state = state("precision")?;
    write(
        &state,
        "n.csv",
        "a,b\n0.1,1.3333333333333333\n0.6666666666666666,2\n",
    )?;
    run(&mut state, "import delimited using n.csv, clear asdouble")?;
    run(&mut state, "export delimited using o.csv, replace")?;
    assert_eq!(
        read(&state, "o.csv")?,
        "a,b\n.1,1.333333333333333\n.6666666666666666,2\n"
    );
    run(&mut state, "import delimited using n.csv, clear")?;
    run(&mut state, "export delimited using o.csv, replace")?;
    assert_eq!(read(&state, "o.csv")?, "a,b\n.1,1.3333334\n.66666669,2\n");
    Ok(())
}

#[test]
fn outsheet_defaults_and_options() -> TestResult {
    let mut state = labelled_state("outsheet")?;
    run(&mut state, "outsheet using o, replace")?;
    assert_eq!(state.output, "(note: file o.out not found)\n");
    assert_eq!(
        read(&state, "o.out")?,
        "id\td\ts\tb\n\"one\"\t0.33\t\"plain\"\t1\n\"two\"\t0.50\t\"has,comma\"\t\n3\t1.00\t\"has\"quote\"\t2\n4\t1.50\t\"x\"\t4\n"
    );
    run(
        &mut state,
        "outsheet id s using o.csv if id > 1, replace comma nolabel",
    )?;
    assert_eq!(
        read(&state, "o.csv")?,
        "id,s\n2,\"has,comma\"\n3,\"has\"quote\"\n4,\"x\"\n"
    );
    run(
        &mut state,
        "outsheet s b using o.out in 1/2, replace noquote nonames delimiter(\";\")",
    )?;
    assert_eq!(read(&state, "o.out")?, "plain;1\nhas,comma;\n");
    assert_eq!(rc(&mut state, "outsheet using o.out"), Some(602));
    assert_eq!(
        rc(&mut state, "outsheet using o.out, comma delimiter(\";\")"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "outsheet using o.out, delimiter(\"ab\")"),
        Some(198)
    );
    assert_eq!(rc(&mut state, "outsheet foo using q.out"), Some(111));
    assert_eq!(rc(&mut state, "outsheet using q.out, tab"), Some(198));
    Ok(())
}

#[test]
fn outsheet_applies_display_formats() -> TestResult {
    let mut state = state("outsheet_formats")?;
    write(
        &state,
        "n.csv",
        "a,b,c,d,e\n0.3333333333333333,1234567.891,123456789.5,0.0000001,3\n",
    )?;
    run(&mut state, "import delimited using n.csv, clear asdouble")?;
    run(&mut state, "format e %05.0f")?;
    run(&mut state, "outsheet using o.out, replace")?;
    assert_eq!(
        read(&state, "o.out")?,
        "a\tb\tc\td\te\n.33333333\t1234567.9\t1.235e+08\t1.000e-07\t00003\n"
    );
    run(&mut state, "format a %10.3e")?;
    run(&mut state, "format b %12.2fc")?;
    run(&mut state, "outsheet using o.out, replace")?;
    assert!(read(&state, "o.out")?.contains("3.333e-01\t1234567.89\t"));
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
