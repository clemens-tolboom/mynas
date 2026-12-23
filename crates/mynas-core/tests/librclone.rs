use mynas_core::{Error, Rclone};
use serde_json::json;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

const FILE: &str = "mynas-✓.txt";

#[test]
fn local_rpc() -> Result<(), Box<dyn std::error::Error>> {
    // Start the same test binary with a clean environment before Go starts.
    // All RPCs, including recovery, run in that single process.
    if env::var_os("MYNAS_RPC_CHILD").is_some() {
        return exercise_rpc();
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/rust");
    fs::create_dir_all(&root)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = root
        .canonicalize()?
        .join(format!("rpc-{}-{stamp}", process::id()));
    fs::create_dir(&dir)?;
    let run = || -> std::io::Result<_> {
        fs::create_dir(dir.join("rclone"))?;
        let config = dir.join("rclone/rclone.conf");
        fs::write(&config, b"")?;
        fs::create_dir(dir.join("bin"))?;
        fs::create_dir(dir.join("source"))?;
        fs::write(dir.join("source").join(FILE), "local test")?;
        Command::new(env::current_exe()?)
            .args(["--exact", "local_rpc", "--nocapture"])
            .current_dir(&dir)
            .env_clear()
            .env("MYNAS_RPC_CHILD", "1")
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", &dir)
            .env("PATH", dir.join("bin"))
            .env("RCLONE_CONFIG", config)
            .output()
    };
    let result = run();
    fs::remove_dir_all(&dir)?;
    let output = result?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("test-token-value"),
        "RPC input leaked to stderr"
    );
    assert!(
        output.status.success(),
        "isolated librclone test failed: {}\n{stderr}",
        String::from_utf8_lossy(&output.stdout)
    );
    Ok(())
}

fn exercise_rpc() -> Result<(), Box<dyn std::error::Error>> {
    let mut rclone = Rclone::initialize()?;
    let info = rclone.rpc("core/version", &json!({}))?;
    assert_eq!(info["version"], include_str!("../librclone.version").trim());
    let paths = rclone.rpc("config/paths", &json!({}))?;
    assert_eq!(paths["config"], env::var("RCLONE_CONFIG")?);

    let params = json!({"fs": env::current_dir()?.join("source"), "remote": ""});
    let first = rclone.rpc("operations/list", &params)?;
    assert_eq!(first["list"][0]["Path"], FILE);
    let error = rclone
        .rpc("mynas/unknown", &json!({"token": "test-token-value"}))
        .unwrap_err();
    assert!(matches!(&error, Error::Rpc { method, status: 404 } if method == "mynas/unknown"));
    assert!(!error.to_string().contains("test-token-value"));
    let second = rclone.rpc("operations/list", &params)?;
    assert_eq!(second["list"][0]["Path"], FILE);
    drop(rclone);
    assert!(matches!(
        Rclone::initialize(),
        Err(Error::AlreadyInitialized)
    ));
    Ok(())
}
