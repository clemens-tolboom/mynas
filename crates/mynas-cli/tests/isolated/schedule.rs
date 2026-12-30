use super::{Fixture, Result, aliases};
use std::fs;

pub(super) fn check(parent: &Fixture) -> Result<()> {
    let fixture = Fixture(parent.0.join("schedule"));
    let root = &fixture.0;
    for dir in [
        "device/test",
        "cloud/second",
        "files",
        "family",
        "nas/home",
        "bin",
    ] {
        fs::create_dir_all(root.join(dir))?;
    }
    fs::write(root.join("selected.conf"), aliases(root))?;
    fs::write(
        root.join("mynas.conf"),
        "NAS_HOME=home\nSOURCES=device/test,cloud/second\nLOG_ENABLED=true\n",
    )?;
    fs::write(
        root.join("device/test/config.conf"),
        "OWNER=Alice\nNAS_REMOTE=nas:\nSOURCE_PATH=~/files\n",
    )?;
    fs::write(
        root.join("cloud/second/config.conf"),
        "OWNER=Bob\nNAS_REMOTE=nas:\nSOURCE_REMOTE=family:\n",
    )?;
    fs::write(root.join("device/test/excludes.txt"), "")?;
    fs::write(root.join("cloud/second/excludes.txt"), "")?;
    fs::write(root.join("family/data"), "cloud")?;
    fs::write(root.join("files/data"), "device")?;
    fs::write(
        root.join("schedules.env"),
        include_str!("../../../../test.schedules.env").replace("mynas-test-unused:", "nas:"),
    )?;
    let report = fixture.command(&["doctor", "--json"], 0)?;
    let _: serde_json::Value = serde_json::from_str(&report)?;
    let state = root.join("state/mynas");
    let preview = fixture.command(&["schedule", "--dry-run"], 0)?;
    assert!(preview.contains("device/test due") && preview.contains("cloud/second due"));
    assert!(!state.exists());
    fixture.command(&["schedule"], 0)?;
    fixture.command(&["schedule", "--nas-probe-path", "nas:missing", "--run"], 2)?;
    let run = ["schedule", "--run"];
    for (name, msg) in [
        ("schedule.lock", "another scheduler"),
        ("transfer.lock", "another transfer"),
    ] {
        let lock = fs::File::create(state.join(name))?;
        lock.try_lock()?;
        assert!(fixture.command(&run, 0)?.contains(msg));
    }
    let base = root.join("nas/home/backups");
    assert!(!base.exists());
    let device = base.join("device/test");
    fs::create_dir_all(&device)?;
    fs::write(device.join("current"), "block")?;
    fixture.command(&run, 1)?;
    let first = state.join("scheduled-success-device-test");
    assert!(!first.exists());
    assert!(state.join("scheduled-success-cloud-second").is_file());
    assert_eq!(
        fs::read_to_string(base.join("cloud/second/current/data"))?,
        "cloud"
    );
    fs::rename(device.join("current"), device.join("block"))?;
    assert!(
        fixture
            .command(&run, 0)?
            .contains("Starting backup for 1 source")
    );
    assert!(first.is_file());
    assert_eq!(fs::read_to_string(device.join("current/data"))?, "device");
    assert!(fixture.command(&run, 0)?.contains("no sources due"));
    Ok(())
}
