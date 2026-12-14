use std::io::Write;
use std::process::ExitCode;

fn serve_mcp(flags: &[String]) -> ExitCode {
    let config = match opendo_cli::McpConfig::from_args(flags) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}\nr({});", error.return_code());
            return ExitCode::FAILURE;
        }
    };
    let stdin = std::io::stdin();
    match opendo_cli::McpServer::new(config).serve(stdin.lock(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some((first, flags)) = args.split_first() {
        if first == "mcp" {
            return serve_mcp(flags);
        }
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
