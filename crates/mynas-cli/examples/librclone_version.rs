//! Keep the Go runtime out of local config commands, even at process startup.
use mynas_core::{LIBRCLONE_PIN, Rclone};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rclone = Rclone::initialize()?;
    let version = rclone.version()?;
    println!("mynas-cli {}", env!("CARGO_PKG_VERSION"));
    println!("mynas-core {}", mynas_core::VERSION);
    println!("librclone {version} (pinned {LIBRCLONE_PIN})");
    if version != LIBRCLONE_PIN {
        return Err("linked librclone version differs from librclone.version".into());
    }
    Ok(())
}
