use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("mcp") {
        let stdin = std::io::stdin();
        return match opendo_cli::McpServer::default().serve(stdin.lock(), std::io::stdout()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    if let [command, file] = args.as_slice() {
        if command == "run" {
            let (output, result) = opendo_cli::run_do(std::path::Path::new(file));
            let _ = std::io::stdout().write_all(output.as_bytes());
            return match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    match opendo_cli::run(&args) {
        Ok(text) => {
            let _ = std::io::stdout().write_all(text.as_bytes());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}\nr({});", error.return_code());
            ExitCode::FAILURE
        }
    }
}
