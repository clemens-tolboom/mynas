mod args;
#[cfg(feature = "librclone")]
mod live;
mod local;

use args::{Command, HELP};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Ok(argv) = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>()
    else {
        eprintln!("arguments must be valid UTF-8");
        return ExitCode::from(2);
    };
    let args = match args::parse(argv.into_iter()) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    match args.command {
        Command::Version => {
            println!("mynas-cli {}", env!("CARGO_PKG_VERSION"));
            println!("mynas-core {}", mynas_core::VERSION);
            println!("librclone pin {}", mynas_core::LIBRCLONE_PIN);
            ExitCode::SUCCESS
        }
        Command::Help => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        command => local::run(command, args.config),
    }
}
