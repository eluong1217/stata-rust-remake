use opendo_cli::{McpConfig, McpServer};
use serde_json::{json, Value};

fn exchange(server: &mut McpServer, requests: &[Value]) -> Vec<Value> {
    let input: String = requests.iter().map(|r| format!("{r}\n")).collect();
    let mut output = Vec::new();
    server.serve(input.as_bytes(), &mut output).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn call(id: u32, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

fn text(response: &Value) -> &str {
    response["result"]["content"][0]["text"].as_str().unwrap()
}

#[test]
fn lists_tools_and_runs_do_files() {
    let mut server = McpServer::default();
    let dir = std::env::temp_dir().join(format!("opendo-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let do_file = dir.join("t.do");
    std::fs::write(&do_file, "clear\ncount\n").unwrap();
    let responses = exchange(
        &mut server,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "run_do", json!({"path": do_file.to_str().unwrap()})),
            call(4, "run_do", json!({"source": "count"})),
            call(5, "run_do", json!({"source": "nosuchcmd"})),
            call(6, "describe", json!({"file": "/no/such.dta"})),
        ],
    );
    assert_eq!(responses.len(), 6);
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "opendo");
    let names: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "run_do",
            "results",
            "data",
            "snapshot",
            "restore",
            "snapshots",
            "undo",
            "describe",
            "list",
            "export"
        ]
    );
    for index in [2, 3] {
        assert_eq!(responses[index]["result"]["isError"], false);
        assert!(text(&responses[index]).contains('0'));
    }
    assert_eq!(responses[4]["result"]["isError"], true);
    assert!(text(&responses[4]).contains("r(199);"));
    assert!(text(&responses[5]).contains("r(601);"));
}

#[test]
fn unknown_method_is_a_json_rpc_error() {
    let mut server = McpServer::default();
    let responses = exchange(
        &mut server,
        &[json!({"jsonrpc": "2.0", "id": 9, "method": "bogus"})],
    );
    assert_eq!(responses[0]["error"]["code"], -32601);
}

fn structured(server: &mut McpServer, name: &str, arguments: Value) -> Value {
    exchange(server, &[call(1, name, arguments)])[0]["result"]["structuredContent"].clone()
}

fn run(server: &mut McpServer, source: &str) -> Value {
    structured(server, "run_do", json!({"source": source}))
}

const AUTO: &str = "clear\nset obs 6\ngen x = _n\ngen z = 2*x + mod(_n, 2)\nreplace x = .a in 6\n";

#[test]
fn regress_returns_e_matrices_with_names() {
    let mut server = McpServer::default();
    let result = run(&mut server, &format!("{AUTO}regress z x"));
    assert_eq!(result["rc"], 0);
    let b = &result["e"]["matrices"]["b"];
    assert_eq!(b["columns"], json!(["x", "_cons"]));
    assert!((b["values"][0][0].as_f64().unwrap() - 2.0).abs() < 0.5);
    let v = &result["e"]["matrices"]["V"];
    assert_eq!(v["rows"], json!(["x", "_cons"]));
    assert_eq!(v["values"].as_array().unwrap().len(), 2);
    assert_eq!(result["e"]["scalars"]["N"], 5.0);
    assert_eq!(result["dataset"]["N"], 6);
    assert_eq!(result["dataset"]["variables"][0]["name"], "x");
    assert_eq!(result["dataset"]["variables"][0]["type"], "float");
    assert_eq!(result["dataset"]["changed"], true);
}

#[test]
fn summarize_returns_r_scalars_and_results_tool_repeats_them() {
    let mut server = McpServer::default();
    let result = run(&mut server, "clear\nset obs 4\ngen x = _n\nsummarize x");
    assert_eq!(result["r"]["scalars"]["mean"], 2.5);
    assert_eq!(result["r"]["scalars"]["N"], 4.0);
    assert_eq!(structured(&mut server, "results", json!({})), result);
}

#[test]
fn errors_carry_their_return_code() {
    let mut server = McpServer::default();
    let response = exchange(
        &mut server,
        &[call(1, "run_do", json!({"source": "nosuchcmd"}))],
    );
    assert_eq!(response[0]["result"]["isError"], true);
    assert_eq!(response[0]["result"]["structuredContent"]["rc"], 199);
    let bad = structured(&mut server, "data", json!({"varlist": "nosuchvar"}));
    assert_eq!(bad["rc"], 111);
}

#[test]
fn data_tool_honours_varlist_if_in_and_cap() {
    let mut server = McpServer::default();
    run(&mut server, AUTO);
    let all = structured(&mut server, "data", json!({"varlist": "x"}));
    assert_eq!(all["rows"].as_array().unwrap().len(), 6);
    assert_eq!(all["rows"][5][0], Value::Null);
    assert_eq!(
        all["missing"],
        json!([{"obs": 6, "variable": "x", "code": ".a"}])
    );
    let filtered = structured(
        &mut server,
        "data",
        json!({"varlist": "x z", "if": "x > 2"}),
    );
    assert_eq!(filtered["variables"], json!(["x", "z"]));
    assert_eq!(filtered["obs"], json!([3, 4, 5, 6]));
    let ranged = structured(&mut server, "data", json!({"in": "2/4"}));
    assert_eq!(ranged["obs"], json!([2, 3, 4]));
    let capped = structured(&mut server, "data", json!({"rows": 2}));
    assert_eq!(capped["rows"].as_array().unwrap().len(), 2);
    assert_eq!(capped["matched"], 6);
    assert_eq!(capped["truncated"], true);
}

#[test]
fn new_tools_have_json_schemas() {
    let mut server = McpServer::default();
    let response = exchange(
        &mut server,
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})],
    );
    let tools = response[0]["result"]["tools"].as_array().unwrap();
    for name in ["results", "data"] {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
    let data = tools.iter().find(|t| t["name"] == "data").unwrap();
    for key in ["varlist", "if", "in", "rows"] {
        assert!(data["inputSchema"]["properties"][key].is_object());
    }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("opendo-guard-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

fn guarded(config: McpConfig) -> McpServer {
    McpServer::new(config)
}

#[test]
fn snapshot_and_restore_round_trip_data_and_results() {
    let mut server = McpServer::default();
    run(&mut server, "clear\nset obs 4\ngen x = _n\nsummarize x");
    let before = structured(&mut server, "results", json!({}));
    let made = structured(&mut server, "snapshot", json!({"name": "a"}));
    assert_eq!(made["name"], "a");
    run(&mut server, "replace x = 0\nset obs 9\nsummarize x");
    assert_ne!(structured(&mut server, "results", json!({})), before);
    let restored = structured(&mut server, "restore", json!({"name": "a"}));
    assert_eq!(restored, before);
    assert_eq!(
        structured(&mut server, "data", json!({}))["rows"],
        json!([[1.0], [2.0], [3.0], [4.0]])
    );
    let missing = structured(&mut server, "restore", json!({"name": "nope"}));
    assert_eq!(missing["rc"], 111);
    let listed = structured(&mut server, "snapshots", json!({}));
    assert_eq!(listed["snapshots"][0]["name"], "a");
    assert_eq!(listed["snapshots"][0]["N"], 4);
}

#[test]
fn undo_restores_state_after_drop() {
    let mut server = McpServer::default();
    run(&mut server, "clear\nset obs 3\ngen x = _n\ngen y = 2*x");
    run(&mut server, "drop y\ncount");
    assert_eq!(
        structured(&mut server, "results", json!({}))["dataset"]["variables"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let undone = structured(&mut server, "undo", json!({}));
    assert_eq!(undone["dataset"]["variables"].as_array().unwrap().len(), 2);
    let again = structured(&mut server, "undo", json!({}));
    assert_eq!(again["dataset"]["N"], 0);
    let extra = structured(&mut server, "undo", json!({}));
    assert_eq!(extra["rc"], 198);
}

#[test]
fn snapshot_cap_evicts_the_oldest() {
    let mut server = guarded(McpConfig {
        max_snapshots: 2,
        ..McpConfig::default()
    });
    for name in ["a", "b", "c"] {
        structured(&mut server, "snapshot", json!({"name": name}));
    }
    let listed = structured(&mut server, "snapshots", json!({}));
    let names: Vec<&str> = listed["snapshots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["b", "c"]);
    assert_eq!(
        structured(&mut server, "restore", json!({"name": "a"}))["rc"],
        111
    );
}

#[test]
fn writes_outside_the_root_are_refused_and_leave_no_file() {
    let root = tmp("root");
    let outside = tmp("outside");
    let mut server = guarded(McpConfig {
        root: Some(root.clone()),
        ..McpConfig::default()
    });
    let target = outside.join("x.dta");
    let setup = "clear\nset obs 2\ngen x = _n\n";
    let refused = run(
        &mut server,
        &format!("{setup}save \"{}\", replace", target.display()),
    );
    assert_eq!(refused["rc"], 603);
    assert!(!target.exists());
    let abbreviated = run(&mut server, &format!("qui sa \"{}\"", target.display()));
    assert_eq!(abbreviated["rc"], 603);
    let sneaky = run(&mut server, "save \"../escape.dta\"");
    assert_eq!(sneaky["rc"], 603);
    assert!(!root.parent().unwrap().join("escape.dta").exists());
    let csv = outside.join("x.csv");
    let exported = run(
        &mut server,
        &format!("export delimited using \"{}\"", csv.display()),
    );
    assert_eq!(exported["rc"], 603);
    assert!(!csv.exists());
    let moved = run(&mut server, &format!("cd \"{}\"", outside.display()));
    assert_eq!(moved["rc"], 603);
    let shell = run(&mut server, "shell touch hacked");
    assert_eq!(shell["rc"], 603);
    let response = exchange(
        &mut server,
        &[call(1, "run_do", json!({"source": "save \"/tmp/q.dta\""}))],
    );
    assert!(text(&response[0]).contains("outside the workspace root"));
    let inside = run(&mut server, "save inner.dta");
    assert_eq!(inside["rc"], 0);
    assert!(root.join("inner.dta").exists());
    let tool = exchange(
        &mut server,
        &[call(
            2,
            "export",
            json!({"file": root.join("inner.dta").to_str().unwrap(), "format": "csv", "out": csv.to_str().unwrap()}),
        )],
    );
    assert_eq!(tool[0]["result"]["isError"], true);
    assert!(text(&tool[0]).contains("r(603);"));
    assert!(!csv.exists());
}

#[test]
fn read_only_refuses_save() {
    let root = tmp("ro");
    let mut server = guarded(McpConfig {
        read_only: true,
        ..McpConfig::default()
    });
    let target = root.join("r.dta");
    let result = run(
        &mut server,
        &format!("clear\nset obs 1\nsave \"{}\"", target.display()),
    );
    assert_eq!(result["rc"], 603);
    assert!(!target.exists());
    assert_eq!(run(&mut server, "count")["rc"], 0);
}

#[test]
fn time_limit_breaks_an_infinite_loop() {
    let mut server = guarded(McpConfig {
        time_limit: Some(std::time::Duration::from_millis(200)),
        ..McpConfig::default()
    });
    let started = std::time::Instant::now();
    let result = run(&mut server, "while 1 {\n}");
    assert_eq!(result["rc"], 1);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    assert_eq!(run(&mut server, "count")["rc"], 0);
}

#[test]
fn flags_parse_into_a_config() {
    let root = tmp("flags");
    let args: Vec<String> = [
        "--root",
        root.to_str().unwrap(),
        "--read-only",
        "--time-limit",
        "2.5",
        "--max-snapshots",
        "3",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let config = McpConfig::from_args(&args).unwrap();
    assert_eq!(config.root, Some(root));
    assert!(config.read_only);
    assert_eq!(config.max_snapshots, 3);
    assert!(config.time_limit.is_some());
    assert!(McpConfig::from_args(&["--root".to_string(), "/no/such/dir".to_string()]).is_err());
    assert!(McpConfig::from_args(&["--bogus".to_string()]).is_err());
}
