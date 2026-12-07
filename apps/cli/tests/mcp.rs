use opendo_cli::McpServer;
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
        ["run_do", "results", "data", "describe", "list", "export"]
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
