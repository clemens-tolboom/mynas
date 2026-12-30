mod args;
#[cfg(feature = "librclone")]
mod live;
mod local;
mod schedule;
mod summary;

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
        Command::Manifest => {
            println!("{:#}", mynas_core::release::manifest());
            ExitCode::SUCCESS
        }
        Command::Version => {
            println!("mynas-cli {}", env!("CARGO_PKG_VERSION"));
            println!("mynas-core {}", mynas_core::VERSION);
            println!("librclone pin {}", mynas_core::LIBRCLONE_PIN);
            ExitCode::SUCCESS
        }
        Command::Summary(mode, json) => {
            let result = mynas_core::plan::log_path()
                .map_err(Into::into)
                .and_then(|path| summary::summarize(&path, mode, json));
            match result {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("summary: {error}");
                    ExitCode::from(2)
                }
            }
        }
        Command::Help => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        command => local::run(command, args.config),
    }
}
