//! Check CLI diagnostics at each verbosity level.
use super::{Fixture, Result, aliases};
use std::fs;
use std::path::Path;
use std::process::Command;

pub(super) fn check(parent: &Fixture) -> Result<()> {
    check_default_log(parent)?;
    check_duplicates(parent)?;
    check_unwritable_log(parent)?;
    // Configured level, arguments, effective level.
    for (configured, args, expected) in [
        (0, "backup", 0),
        (0, "backup -v", 1),
        (1, "backup", 1),
        (1, "backup -v", 1),
        (1, "backup -vv", 2),
        (1, "backup -v -v", 2),
        (1, "-v backup -v", 2),
        (1, "backup -vvvv", 2),
        (2, "backup", 2),
        (2, "backup -v", 1),
        (0, "--verbose backup --verbose", 2),
    ] {
        let fixture = setup(parent, configured, true)?;
        let mut cmd = command(&fixture);
        cmd.args(args.split_whitespace()).arg("--all");
        let log = log_path(&fixture);
        let preview = cmd.arg("--dry-run").output()?;
        assert!(preview.status.success(), "{preview:?}");
        let plan = String::from_utf8(preview.stdout)?;
        assert_eq!(
            plan.split_whitespace().last(),
            Some(["--create-empty-src-dirs", "-v", "-vv"][expected])
        );
        assert!(!log.exists());
        let mut cmd = command(&fixture);
        let output = cmd.args(args.split_whitespace()).arg("--all").output()?;
        assert!(output.status.success(), "{cmd:?}: {output:?}");
        let err = String::from_utf8(output.stderr)?;
        let contents = fs::read_to_string(log)?;
        assert!(
            contents.contains(&format!("(verbosity={expected})")),
            "{contents}"
        );
        for text in [&err, &contents] {
            assert!(
                !text.contains("ERROR") && !text.contains("CRITICAL"),
                "{text}"
            );
            assert_eq!(
                text.contains("sample.txt: Copied"),
                expected >= 1,
                "{cmd:?}: {text}"
            );
            assert_eq!(
                text.contains("Transferred:"),
                expected >= 1,
                "{cmd:?}: {text}"
            );
            assert_eq!(text.contains("DEBUG"), expected == 2, "{cmd:?}: {text}");
            assert!(!text.contains("with parameters map[") && !text.contains("reply map["));
        }
        assert!(!String::from_utf8(output.stdout)?.contains("DEBUG"));
    }
    let fixture = setup(parent, 2, false)?;
    let output = command(&fixture).args(["backup", "--all"]).output()?;
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8(output.stderr)?.contains("DEBUG"));
    assert!(!log_path(&fixture).exists());
    drop(fixture);

    // A failure remains visible at NOTICE and is recorded in the user log.
    let fixture = setup(parent, 0, true)?;
    let base = fixture.0.join("nas/home/backups/device/test");
    fs::create_dir_all(&base)?;
    fs::write(base.join("current"), "blocking file")?;
    let output = command(&fixture).args(["backup", "--all"]).output()?;
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let err = String::from_utf8(output.stderr)?;
    assert!(err.contains("failed sources: device/test"));
    let log = fs::read_to_string(log_path(&fixture))?;
    assert!(log.contains("backup sync failed for device/test"));
    for text in [&err, &log] {
        assert!(
            text.contains("ERROR") || text.contains("CRITICAL"),
            "{text}"
        );
    }
    Ok(())
}

fn check_default_log(parent: &Fixture) -> Result<()> {
    let fixture = setup(parent, 0, true)?;
    let old = fixture.0.join("Library/Logs/mynas/mynas.log");
    fs::create_dir_all(old.parent().unwrap())?;
    fs::write(&old, "previous log")?;
    let log = fixture.0.join(".local/state/mynas/mynas.log");
    for state in [None, Some(""), Some("relative")] {
        let mut cmd = command(&fixture);
        cmd.env_remove("XDG_STATE_HOME");
        if let Some(value) = state {
            cmd.env("XDG_STATE_HOME", value);
        }
        let result = cmd.arg("check").output()?;
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8(result.stdout)?.contains(&log.display().to_string()));
        assert!(!log.exists());
    }
    let result = command(&fixture)
        .env_remove("XDG_STATE_HOME")
        .args(["backup", "--all"])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    assert!(fs::read_to_string(log)?.contains("backup sync finished"));
    assert_eq!(fs::read_to_string(old)?, "previous log");
    Ok(())
}

fn setup(parent: &Fixture, level: u8, enabled: bool) -> Result<Fixture> {
    let dir = parent.0.join("verbosity");
    fs::create_dir(&dir)?;
    let fixture = Fixture(dir);
    let root = &fixture.0;
    for folder in ["device/test", "files", "nas", "bin"] {
        fs::create_dir_all(root.join(folder))?;
    }
    fs::write(root.join("selected.conf"), aliases(root))?;
    fs::write(
        root.join("mynas.conf"),
        format!(
            "NAS_HOME=home\nSOURCES=device/test\nLOG_ENABLED={enabled}\nLOG_VERBOSITY={level}\n"
        ),
    )?;
    fs::write(
        root.join("device/test/config.conf"),
        "OWNER=Test\nNAS_REMOTE=nas:\nSOURCE_PATH=~/files\n",
    )?;
    fs::write(root.join("device/test/excludes.txt"), "")?;
    fs::write(root.join("files/sample.txt"), "new file")?;
    Ok(fixture)
}

fn command(fixture: &Fixture) -> Command {
    let mut cmd = fixture.isolated(Path::new(env!("CARGO_BIN_EXE_mynas")));
    cmd.env("PATH", fixture.0.join("bin"))
        .args(["--config", "mynas.conf"]);
    cmd
}

fn log_path(fixture: &Fixture) -> std::path::PathBuf {
    fixture.0.join("state/mynas/mynas.log")
}

fn check_unwritable_log(parent: &Fixture) -> Result<()> {
    let fixture = setup(parent, 1, true)?;
    fs::write(fixture.0.join("state"), "blocks the log directory")?;
    let result = command(&fixture).args(["backup", "--all"]).output()?;
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert!(fs::read_dir(fixture.0.join("nas"))?.next().is_none());
    Ok(())
}

fn check_duplicates(parent: &Fixture) -> Result<()> {
    // The tiny ZIP has two entries called first and three called second.
    // Local file systems cannot otherwise represent these name collisions.
    let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/duplicates.zip")
        .canonicalize()?;
    for (level, enabled) in [(0, true), (1, true), (2, true), (1, false)] {
        let fixture = setup(parent, level, enabled)?;
        let root = &fixture.0;
        fs::write(
            root.join("selected.conf"),
            format!(
                "{}\n[files]\ntype = archive\nremote = {}\n",
                aliases(root),
                archive.display()
            ),
        )?;
        fs::create_dir_all(root.join("cloud/files"))?;
        fs::write(
            root.join("cloud/files/config.conf"),
            "OWNER=test\nNAS_REMOTE=nas:\nSOURCE_REMOTE=files:\n",
        )?;
        fs::write(root.join("cloud/files/excludes.txt"), "")?;
        fs::write(
            root.join("mynas.conf"),
            format!(
                "NAS_HOME=home\nSOURCES=cloud/files\nLOG_ENABLED={enabled}\nLOG_VERBOSITY={level}\n"
            ),
        )?;
        let result = command(&fixture).args(["backup", "--all"]).output()?;
        assert!(result.status.success(), "{result:?}");
        let err = String::from_utf8(result.stderr)?;
        let notice = "Duplicate object found in source - ignoring";
        let grouped = enabled && level < 2;
        assert_eq!(
            err.matches(notice).count(),
            if grouped { 1 } else { 3 },
            "{err}"
        );
        assert_eq!(
            err.contains("files: Skipped 3 duplicate source files in total"),
            grouped,
            "{err}"
        );
        let log = log_path(&fixture);
        if enabled {
            assert_eq!(fs::read_to_string(log)?.matches(notice).count(), 3);
        } else {
            assert!(!log.exists());
        }
    }
    Ok(())
}
