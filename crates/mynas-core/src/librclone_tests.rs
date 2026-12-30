use crate::sources::{Origin, Source};
use crate::{Error, Rclone};
use serde_json::json;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

const FILE: &str = "mynas-✓.txt";

#[test]
fn local_rpc() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/rust");
    fs::create_dir_all(&root)?;
    let root = root.canonicalize()?;
    // Start the same test binary with a clean environment before Go starts.
    // All RPCs, including recovery, run in that single process.
    if let Some(name) = env::var_os("MYNAS_RPC_CHILD") {
        let cwd = env::current_dir()?;
        assert_eq!(cwd.parent(), Some(root.as_path()));
        assert_eq!(cwd.file_name(), Some(name.as_os_str()));
        assert!(name.to_string_lossy().starts_with("rpc-"));
        return exercise_rpc();
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let name = format!("rpc-{}-{stamp}", process::id());
    let dir = root.join(&name);
    fs::create_dir(&dir)?;
    let run = || -> std::io::Result<_> {
        fs::create_dir(dir.join("rclone"))?;
        fs::write(dir.join("rclone/rclone.conf"), b"[unused]\ntype = local\n")?;
        let config = dir.join("selected.conf");
        fs::write(&config, b"")?;
        fs::create_dir(dir.join("bin"))?;
        fs::create_dir(dir.join("source"))?;
        fs::write(dir.join("source").join(FILE), "local test")?;
        Command::new(env::current_exe()?)
            .args(["--exact", "librclone_tests::local_rpc", "--nocapture"])
            .current_dir(&dir)
            .env_clear()
            .env("MYNAS_RPC_CHILD", name)
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", &dir)
            .env("PATH", dir.join("bin"))
            .env("RCLONE_CONFIG", config)
            .output()
    };
    let result = run();
    fs::remove_dir_all(&dir)?;
    let output = result?;
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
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
    assert_eq!(info["version"], crate::LIBRCLONE_PIN);
    let paths = rclone.rpc("config/paths", &json!({}))?;
    assert_eq!(paths["config"], env::var("RCLONE_CONFIG")?);

    let params = json!({"fs": env::current_dir()?.join("source"), "remote": ""});
    let log = fs::File::options()
        .create_new(true)
        .append(true)
        .open("test.log")?;
    rclone.rpc("options/set", &json!({"main": {"LogLevel": "DEBUG"}}))?;
    rclone.rpc("mynas/log", &json!({"fd": log.as_raw_fd()}))?;
    let token = json!({"token": "test-token-value"});
    assert_eq!(rclone.rpc("rc/noop", &token)?, token);
    let first = rclone.rpc("operations/list", &params)?;
    assert_eq!(first["list"][0]["Path"], FILE);
    let error = rclone
        .rpc("mynas/unknown", &json!({"token": "test-token-value"}))
        .unwrap_err();
    assert!(matches!(&error, Error::Rpc { method, status: 404 } if method == "mynas/unknown"));
    assert!(!error.to_string().contains("test-token-value"));
    let second = rclone.rpc("operations/list", &params)?;
    assert_eq!(second["list"][0]["Path"], FILE);
    rclone.rpc("mynas/log", &json!({}))?;
    let recorded = fs::read_to_string("test.log")?;
    assert!(recorded.contains("DEBUG"));
    assert!(!recorded.contains("test-token-value"));
    exercise_mirror(&mut rclone)?;
    assert_eq!(fs::read_to_string("test.log")?, recorded);
    drop(rclone);
    assert!(matches!(
        Rclone::initialize(),
        Err(Error::AlreadyInitialized)
    ));
    Ok(())
}

fn exercise_mirror(rclone: &mut Rclone) -> Result<(), Box<dyn std::error::Error>> {
    let root = env::current_dir()?;
    let _guard = crate::run::transfer_lock()?;
    let input = root.join("source");
    let destination = root.join("local storage");
    let log = input.join("logs/mynas.log");
    let source = Source {
        origin: Origin::Device(input.clone()),
        destination: destination.to_str().unwrap().into(),
        owner: "test".into(),
        excludes: vec![root.join("template.txt"), root.join("device.txt")],
    };
    fs::create_dir(input.join("empty"))?;
    fs::create_dir(input.join("logs"))?;
    fs::write(&log, "active log")?;
    fs::write(&source.excludes[0], "*.tmp\n")?;
    fs::write(&source.excludes[1], "/private.txt\n")?;
    fs::write(input.join("cache.tmp"), "template")?;
    fs::write(input.join("private.txt"), "device")?;
    fs::write(input.join("deleted.txt"), "recover me")?;

    rclone.sync_locked(&source.prepare_sync(Some(&log))?)?;
    let current = destination.join("current");
    assert_eq!(fs::read_to_string(current.join(FILE))?, "local test");
    assert!(current.join("empty").is_dir());
    for path in ["cache.tmp", "private.txt", "logs/mynas.log"] {
        assert!(
            !current.join(path).exists(),
            "unexpected mirror entry {path}"
        );
    }
    assert!(rclone.list_versions(&source)?.is_empty());

    fs::write(input.join(FILE), "updated file with a different size")?;
    fs::remove_file(input.join("deleted.txt"))?;
    rclone.sync_locked(&source.prepare_sync(Some(&log))?)?;
    assert_eq!(
        fs::read_to_string(current.join(FILE))?,
        "updated file with a different size"
    );
    assert!(!current.join("deleted.txt").exists());
    let stamps = rclone.list_versions(&source)?;
    assert_eq!(stamps.len(), 1);
    let old = destination.join("versions").join(&stamps[0]);
    assert_eq!(fs::read_to_string(old.join(FILE))?, "local test");
    assert_eq!(fs::read_to_string(old.join("deleted.txt"))?, "recover me");
    assert_eq!(
        rclone.search(&source, Path::new(FILE))?,
        ["current", &stamps[0]]
    );
    assert_eq!(rclone.search(&source, &input.join("deleted.txt"))?, stamps);
    assert!(rclone.search(&source, Path::new("../secret")).is_err());
    assert!(rclone.search(&source, Path::new("absent"))?.is_empty());

    rclone.sync_locked(&source.prepare_sync(Some(&log))?)?;
    assert_eq!(rclone.list_versions(&source)?, stamps);
    assert_eq!(fs::read_to_string(old.join(FILE))?, "local test");
    Ok(())
}
