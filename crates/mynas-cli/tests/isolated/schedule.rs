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
        include_str!("../../../../fixtures/scheduled.mynas.conf"),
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
    let report = fixture.command(&["doctor", "--json"], 0)?;
    let _: serde_json::Value = serde_json::from_str(&report)?;
    let state = root.join("state/mynas");
    let preview = fixture.command(&["schedule", "--dry-run"], 0)?;
    assert!(preview.contains("Backups due") && preview.contains("Last run took"));
    assert!(preview.lines().any(|line| line.starts_with("device/test ")));
    assert!(
        preview
            .lines()
            .any(|line| line.starts_with("cloud/second "))
    );
    // A logged preview records events but creates no locks or success stamps.
    assert_eq!(fs::read_dir(&state)?.count(), 1);
    assert!(fs::read_to_string(state.join("mynas.log"))?.contains("Preview: 2 due"));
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
    let history = fixture.command(&["events"], 0)?;
    let lines: Vec<_> = history.lines().map(|line| &line[26..]).collect();
    assert_eq!(lines.len(), 6, "{history}");
    for (line, expected) in lines.iter().zip([
        "Backup started: 2 selected",
        "device/test started",
        "device/test failed in ",
        "cloud/second started",
        "cloud/second completed in ",
        "Backup failed: 1/2 successful in ",
    ]) {
        assert!(line.starts_with(expected), "{history}");
    }
    let all = fixture.command(&["events", "--all"], 0)?;
    for step in [
        "Schedule check started",
        "Network accepted",
        "NAS accessible",
        "Cannot read the NAS",
        "Backups due: 2",
        "Skipped: another transfer is running",
    ] {
        assert!(all.contains(step), "{all}");
    }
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
    // Make the cloud source due first, opposite to configured transfer order.
    let second = state.join("scheduled-success-cloud-second");
    let now = std::time::SystemTime::now();
    for (path, hours) in [(&first, 2), (&second, 27)] {
        fs::File::open(path)?.set_modified(now - std::time::Duration::from_secs(hours * 3600))?;
    }
    let table = fixture.command(&["schedule"], 0)?;
    let rows: Vec<_> = table
        .lines()
        .filter(|line| line.starts_with("device/") || line.starts_with("cloud/"))
        .collect();
    assert_eq!(rows.len(), 2, "{table}");
    assert!(
        rows[0].starts_with("cloud/second ") && rows[1].starts_with("device/test "),
        "{table}"
    );
    for line in rows {
        assert!(
            line.contains("hours ago") && line.contains(" min") && !line.contains("failed"),
            "{line}"
        );
    }
    interrupted_run(&fixture)?;
    Ok(())
}

fn interrupted_run(fixture: &Fixture) -> Result<()> {
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    let root = &fixture.0;
    let state = root.join("state/mynas");
    let first = state.join("scheduled-success-device-test");
    let second = state.join("scheduled-success-cloud-second");
    let log = state.join("mynas.log");
    for path in [&first, &second, &log] {
        fs::remove_file(path)?;
    }

    // Block the second source on its profile so the first has definitely finished.
    let profile = root.join("cloud/second/config.conf");
    fs::rename(&profile, profile.with_extension("saved"))?;
    assert!(Command::new("mkfifo").arg(&profile).status()?.success());
    let mut child = fixture
        .isolated(Path::new(env!("CARGO_BIN_EXE_mynas")))
        .env("PATH", root.join("bin"))
        .args(["--config", "mynas.conf", "schedule", "--run"])
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let reached_second = loop {
        if fs::read_to_string(&log)
            .is_ok_and(|s| s.contains("backup sync started for cloud/second"))
        {
            break true;
        }
        if Instant::now() >= deadline || child.try_wait()?.is_some() {
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    child.kill()?;
    child.wait()?;
    assert!(reached_second, "scheduler did not reach the second source");
    assert!(first.is_file(), "lost the completed source's interval");
    assert!(!second.exists());
    fs::remove_file(&profile)?;
    fs::rename(profile.with_extension("saved"), profile)?;
    let completed = first.metadata()?.modified()?;
    fixture.command(&["backup", "--all"], 0)?;
    let manual = fixture.command(&["events"], 0)?;
    assert!(manual.contains("Backup completed: 2/2 successful"));
    assert!(manual.contains("cloud/second completed"));
    assert_eq!(first.metadata()?.modified()?, completed);
    assert!(!second.exists(), "manual sync started a schedule interval");

    // Recording a scheduled success must also work without the session log.
    let config = root.join("mynas.conf");
    let settings = fs::read_to_string(&config)?;
    fs::write(
        config,
        settings.replace("LOG_ENABLED=true", "LOG_ENABLED=false"),
    )?;
    let retry = fixture.command(&["schedule", "--run"], 0)?;
    assert!(retry.contains("Starting backup for 1 source"));
    assert_eq!(first.metadata()?.modified()?, completed);
    assert!(second.is_file());
    Ok(())
}
