use figmify_lib::figma::cli;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["mcp"] {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return ExitCode::FAILURE;
        };
        if let Err(message) = runtime.block_on(figmify_lib::mcp_server::external::stdio()) {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    let json = args.iter().any(|s| s == "--json");
    if args.is_empty() || args.iter().any(|s| s == "--help" || s == "-h") {
        println!("{}", cli::HELP);
        return ExitCode::SUCCESS;
    }
    match cli::run(&args) {
        Ok(value) => {
            if json {
                println!("{value}");
            } else {
                println!("{value:#}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            if json {
                eprintln!("{}", serde_json::json!({"error":error}));
            } else {
                eprintln!("{error}");
            }
            ExitCode::FAILURE
        }
    }
}
