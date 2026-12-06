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
    assert_eq!(names, ["run_do", "describe", "list", "export"]);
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
