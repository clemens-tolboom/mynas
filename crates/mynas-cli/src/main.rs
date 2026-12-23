use std::process::ExitCode;

const HELP: &str = "Usage: mynas --version\n\nThe Rust CLI currently only reports versions.";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    match (flag.as_deref().and_then(|s| s.to_str()), args.next()) {
        (Some("--version" | "-V"), None) => {
            println!("mynas-cli {}", env!("CARGO_PKG_VERSION"));
            println!("mynas-core {}", mynas_core::VERSION);
            println!("librclone pin {}", mynas_core::LIBRCLONE_PIN);
            ExitCode::SUCCESS
        }
        (Some("--help" | "-h"), None) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::from(2)
        }
    }
}
