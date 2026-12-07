use std::io::{self, BufRead, Write};

use crate::results_json::{data_json, results_json, DEFAULT_ROW_CAP};
use opendo_estimate::Frontend;
use opendo_lang::{run_source, Session};
use serde_json::{json, Value};

const PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Default)]
pub struct McpServer {
    frontend: Frontend,
    session: Session,
}

fn text_property(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

fn tool_list() -> Value {
    json!([
        tool(
            "run_do",
            "Run a do-file (path) or inline do-file text (source) in the persistent session. Returns the printed output plus structuredContent with rc, r(), e() and a dataset summary.",
            json!({
                "path": text_property("do-file path"),
                "source": text_property("do-file text"),
            }),
            &[],
        ),
        tool(
            "results",
            "Return rc, r(), e() scalars/macros/matrices and a dataset summary of the persistent session as JSON, without running anything.",
            json!({}),
            &[],
        ),
        tool(
            "data",
            "Return rows of the session dataset as JSON. Missing values are null and listed in `missing` with their code.",
            json!({
                "varlist": text_property("variables (default all)"),
                "if": text_property("if expression"),
                "in": text_property("in range, e.g. 1/10"),
                "rows": {"type": "integer", "description": "row cap (default 100)"},
            }),
            &[],
        ),
        tool(
            "describe",
            "Stata-style describe of a .dta file.",
            json!({"file": text_property(".dta path")}),
            &["file"],
        ),
        tool(
            "list",
            "List observations of a .dta file.",
            json!({"file": text_property(".dta path"), "rows": {"type": "integer"}}),
            &["file"],
        ),
        tool(
            "export",
            "Export a .dta file to csv or parquet.",
            json!({
                "file": text_property(".dta path"),
                "format": text_property("csv or parquet"),
                "out": text_property("output path"),
            }),
            &["file", "format"],
        ),
    ])
}

fn argument<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key)?.as_str()
}

fn tool_result(outcome: Result<String, String>) -> Value {
    let (text, is_error) = match outcome {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

fn structured_result(text: String, is_error: bool, structured: Value) -> Value {
    json!({
        "content": [{"type": "text", "text": text}],
        "structuredContent": structured,
        "isError": is_error,
    })
}

fn cli_tool(name: &str, arguments: &Value) -> Result<String, String> {
    let file = argument(arguments, "file").ok_or("missing argument: file\nr(198);")?;
    let mut args = vec![name.to_string(), file.to_string()];
    if name == "list" {
        if let Some(rows) = arguments.get("rows").and_then(Value::as_u64) {
            args.extend(["--rows".to_string(), rows.to_string()]);
        }
    } else if name == "export" {
        let format = argument(arguments, "format").ok_or("missing argument: format\nr(198);")?;
        args.extend(["--to".to_string(), format.to_string()]);
        if let Some(out) = argument(arguments, "out") {
            args.extend(["--out".to_string(), out.to_string()]);
        }
    }
    crate::run(&args).map_err(|e| format!("{e}\nr({});", e.return_code()))
}

impl McpServer {
    fn run_do(&mut self, arguments: &Value) -> Value {
        let (file, source) = match (argument(arguments, "path"), argument(arguments, "source")) {
            (Some(path), _) => match std::fs::read_to_string(path) {
                Ok(source) => (path.to_string(), source),
                Err(_) => return self.failure(601, format!("file {path} not found")),
            },
            (None, Some(source)) => ("mcp.do".to_string(), source.to_string()),
            (None, None) => return self.failure(198, "run_do needs path or source".to_string()),
        };
        let result = run_source(&mut self.session, &file, &source, &mut self.frontend);
        let mut text = std::mem::take(&mut self.frontend.state.output);
        let rc = result.as_ref().err().map_or(0, |error| error.rc);
        if let Err(error) = &result {
            text.push_str(&error.to_string());
        }
        structured_result(text, result.is_err(), self.results(rc))
    }

    fn results(&self, rc: i32) -> Value {
        results_json(&self.frontend.state, rc)
    }

    fn failure(&self, rc: i32, message: String) -> Value {
        let mut structured = self.results(rc);
        structured["message"] = json!(message);
        structured_result(format!("{message}\nr({rc});"), true, structured)
    }

    fn data(&self, arguments: &Value) -> Value {
        let cap = arguments
            .get("rows")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_ROW_CAP, |rows| rows as usize);
        match data_json(
            &self.frontend.state.data,
            argument(arguments, "varlist"),
            argument(arguments, "if"),
            argument(arguments, "in"),
            cap,
        ) {
            Ok(structured) => structured_result(structured.to_string(), false, structured),
            Err((rc, message)) => self.failure(rc, message),
        }
    }

    fn call(&mut self, params: &Value) -> Option<Value> {
        let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
        Some(match params.get("name")?.as_str()? {
            "run_do" => self.run_do(&arguments),
            "results" => {
                let structured = self.results(self.session.rc);
                structured_result(structured.to_string(), false, structured)
            }
            "data" => self.data(&arguments),
            name @ ("describe" | "list" | "export") => tool_result(cli_tool(name, &arguments)),
            _ => return None,
        })
    }

    pub fn handle(&mut self, request: &Value) -> Option<Value> {
        let id = request.get("id")?.clone();
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let result = match method {
            "initialize" => Some(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "opendo", "version": env!("CARGO_PKG_VERSION")},
            })),
            "ping" => Some(json!({})),
            "tools/list" => Some(json!({"tools": tool_list()})),
            "tools/call" => self.call(&params),
            _ => None,
        };
        Some(match result {
            Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            None => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("unsupported: {method}")},
            }),
        })
    }

    pub fn serve(&mut self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let response = match serde_json::from_str::<Value>(&line) {
                Ok(request) => self.handle(&request),
                Err(error) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": error.to_string()},
                })),
            };
            if let Some(response) = response {
                writeln!(output, "{response}")?;
                output.flush()?;
            }
        }
        Ok(())
    }
}
