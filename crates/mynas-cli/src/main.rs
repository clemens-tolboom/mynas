use mynas_core::{LIBRCLONE_PIN, Rclone};
use serde_json::json;
use std::process::ExitCode;

const HELP: &str = "Usage: mynas --version\n\nThe Rust CLI currently only reports versions.";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    match (flag.as_deref().and_then(|s| s.to_str()), args.next()) {
        (Some("--version" | "-V"), None) => match print_versions() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        },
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

fn print_versions() -> Result<(), Box<dyn std::error::Error>> {
    let mut rclone = Rclone::initialize()?;
    let info = rclone.rpc("core/version", &json!({}))?;
    let version = info["version"]
        .as_str()
        .ok_or("core/version returned no version string")?;

    println!("mynas-cli {}", env!("CARGO_PKG_VERSION"));
    println!("mynas-core {}", mynas_core::VERSION);
    println!("librclone {version} (pinned {LIBRCLONE_PIN})");
    if version != LIBRCLONE_PIN {
        return Err("linked librclone version differs from librclone.version".into());
    }
    Ok(())
}
