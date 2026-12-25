//! Run the same transfers with each CLI. Compare diagnostics by level, not wording.
use super::{Fixture, Result, aliases};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

pub(super) fn check(parent: &Fixture) -> Result<()> {
    for python in [false, true] {
        if python && env::var_os("MYNAS_TEST_INTEROP").is_none() {
            continue;
        }
        check_default_log(parent, python)?;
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
            let mut cmd = command(&fixture, python)?;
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
            let mut cmd = command(&fixture, python)?;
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
        let output = command(&fixture, python)?
            .args(["backup", "--all"])
            .output()?;
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8(output.stderr)?.contains("DEBUG"));
        assert!(!log_path(&fixture).exists());
        drop(fixture);

        // A failure remains visible at NOTICE and is recorded in the user log.
        let fixture = setup(parent, 0, true)?;
        let base = fixture.0.join("nas/homes/test/backups/device/test");
        fs::create_dir_all(&base)?;
        fs::write(base.join("current"), "blocking file")?;
        let output = command(&fixture, python)?
            .args(["backup", "--all"])
            .output()?;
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
        println!(
            "{} logging checks passed",
            if python { "Python" } else { "Rust" }
        );
    }
    Ok(())
}

fn check_default_log(parent: &Fixture, python: bool) -> Result<()> {
    let fixture = setup(parent, 0, true)?;
    let old = fixture.0.join("Library/Logs/mynas/mynas.log");
    fs::create_dir_all(old.parent().unwrap())?;
    fs::write(&old, "previous log")?;
    let log = fixture.0.join(".local/state/mynas/mynas.log");
    for state in [None, Some(""), Some("relative")] {
        let mut cmd = command(&fixture, python)?;
        cmd.env_remove("XDG_STATE_HOME");
        if let Some(value) = state {
            cmd.env("XDG_STATE_HOME", value);
        }
        let result = cmd.arg("check").output()?;
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8(result.stdout)?.contains(&log.display().to_string()));
        assert!(!log.exists());
    }
    let result = command(&fixture, python)?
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
            "NAS_HOME_PREFIX=homes\nSOURCES=device/test\nLOG_ENABLED={enabled}\nLOG_VERBOSITY={level}\n"
        ),
    )?;
    fs::write(
        root.join("device/test/config.conf"),
        "OWNER=Test\nNAS_ACCOUNT=test\nNAS_REMOTE=nas:\nSOURCE_PATH=~/files\n",
    )?;
    fs::write(root.join("device/test/excludes.txt"), "")?;
    fs::write(root.join("files/sample.txt"), "new file")?;
    Ok(fixture)
}

fn command(fixture: &Fixture, python: bool) -> Result<Command> {
    let mut command = if python {
        let mut cmd = fixture.isolated(Path::new("python"));
        cmd.env("PATH", env::var_os("PATH").ok_or("missing PATH")?)
            .args([
                "-I",
                "-B",
                "-c",
                "from mynas.cli import main; raise SystemExit(main())",
            ]);
        cmd
    } else {
        let mut cmd = fixture.isolated(Path::new(env!("CARGO_BIN_EXE_mynas")));
        cmd.env("PATH", fixture.0.join("bin"));
        cmd
    };
    command.args(["--config", "mynas.conf"]);
    Ok(command)
}

fn log_path(fixture: &Fixture) -> std::path::PathBuf {
    fixture.0.join("state/mynas/mynas.log")
}
