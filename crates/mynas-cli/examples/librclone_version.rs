//! Keep the Go runtime out of local config commands, even at process startup.
use mynas_core::{LIBRCLONE_PIN, Rclone};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
