mod corpus;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("corpus") => corpus::run(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask <corpus>");
            2
        }
    };
    std::process::exit(code);
}
