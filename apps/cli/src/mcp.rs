use std::io::{self, BufRead, Write};

use opendo_commands::{
    register_describe, register_egen, register_generation, register_io, register_sorting,
    register_structural, DataState, Registry,
};
use opendo_lang::{run_source, Context, Host, MacroScope, MacroStore, Session, StataError};
use serde_json::{json, Value};

const PROTOCOL_VERSION: &str = "2024-11-05";

struct Frontend {
    registry: Registry<DataState>,
    state: DataState,
}

impl Host for Frontend {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        for (prefix, scope) in [
            ("local ", MacroScope::Local),
            ("global ", MacroScope::Global),
        ] {
            if let Some(body) = command.strip_prefix(prefix) {
                return macros
                    .define(scope, body)
                    .map_err(|e| StataError::new(198, e.to_string()));
            }
        }
        self.registry.execute(command, &mut self.state, context)
    }

    fn condition(&mut self, _expression: &str, _context: Context) -> Result<bool, StataError> {
        Err(StataError::new(198, "conditions are not supported here"))
    }

    fn expand_varlist(&mut self, _varlist: &str) -> Result<Vec<String>, StataError> {
        Err(StataError::new(
            198,
            "varlist expansion is not supported here",
        ))
    }
}

pub struct McpServer {
    frontend: Frontend,
    session: Session,
}

impl Default for McpServer {
    fn default() -> Self {
        let mut registry = Registry::new();
        register_structural(&mut registry);
        register_generation(&mut registry);
        register_egen(&mut registry);
        register_sorting(&mut registry);
        register_io(&mut registry);
        register_describe(&mut registry);
        McpServer {
            frontend: Frontend {
                registry,
                state: DataState::new(),
            },
            session: Session::default(),
        }
    }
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
            "Run a do-file (path) or inline do-file text (source) in the persistent session and return the printed output.",
            json!({
                "path": text_property("do-file path"),
                "source": text_property("do-file text"),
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
    fn run_do(&mut self, arguments: &Value) -> Result<String, String> {
        let (file, source) = match (argument(arguments, "path"), argument(arguments, "source")) {
            (Some(path), _) => (
                path.to_string(),
                std::fs::read_to_string(path)
                    .map_err(|_| format!("file {path} not found\nr(601);"))?,
            ),
            (None, Some(source)) => ("mcp.do".to_string(), source.to_string()),
            (None, None) => return Err("run_do needs path or source\nr(198);".to_string()),
        };
        let result = run_source(&mut self.session, &file, &source, &mut self.frontend);
        let mut text = std::mem::take(&mut self.frontend.state.output);
        match result {
            Ok(()) => Ok(text),
            Err(error) => {
                text.push_str(&error.to_string());
                Err(text)
            }
        }
    }

    fn call(&mut self, params: &Value) -> Option<Value> {
        let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
        let outcome = match params.get("name")?.as_str()? {
            "run_do" => self.run_do(&arguments),
            name @ ("describe" | "list" | "export") => cli_tool(name, &arguments),
            _ => return None,
        };
        Some(tool_result(outcome))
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
