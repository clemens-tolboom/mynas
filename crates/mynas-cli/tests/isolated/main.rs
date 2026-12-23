//! Real CLI exit codes in a child with private local aliases and no executable search path.
mod cli;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<ExitCode> {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/rust");
    fs::create_dir_all(&scratch)?;
    let scratch = scratch.canonicalize()?;
    if let Some(name) = env::var_os("MYNAS_ISOLATED_CHILD") {
        let dir = env::current_dir()?;
        assert_eq!(dir.parent(), Some(scratch.as_path()));
        assert_eq!(dir.file_name(), Some(name.as_os_str()));
        assert!(name.to_string_lossy().starts_with("backup-"));
        assert_eq!(env::var_os("HOME").as_deref(), Some(dir.as_os_str()));
        return cli::run(&dir);
    }
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let root = scratch.join(format!("backup-{}-{nonce}", process::id()));
    fs::create_dir(&root)?;
    let fixture = Fixture(root);
    fixture.exercise()?;
    drop(fixture);
    println!("isolated backup, history, pruning, log and failure recovery passed");
    Ok(ExitCode::SUCCESS)
}

fn aliases(root: &Path) -> String {
    format!(
        "[nas]\ntype = alias\nremote = {}/nas\n\n[family]\ntype = alias\nremote = {}/family\n",
        root.display(),
        root.display()
    )
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            if !std::thread::panicking() {
                panic!("cannot clean up {}: {error}", self.0.display());
            }
            eprintln!("cannot clean up {}: {error}", self.0.display());
        }
    }
}

impl Fixture {
    fn isolated(&self, program: &Path) -> Command {
        let root = &self.0;
        let mut command = Command::new(program);
        command
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root)
            .env("XDG_STATE_HOME", root.join("state"))
            .env("RCLONE_CONFIG", root.join("rclone/rclone.conf"));
        command
    }

    fn command(&self, args: &[&str], expected: i32) -> Result<String> {
        let output = self
            .isolated(&env::current_exe()?)
            .args(args)
            .env("MYNAS_ISOLATED_CHILD", self.0.file_name().unwrap())
            .env("PATH", self.0.join("bin"))
            .output()?;
        assert_eq!(output.status.code(), Some(expected), "{args:?}: {output:?}");
        if args == ["backup", "--all"] && expected == 1 {
            let err = String::from_utf8(output.stderr)?;
            assert!(err.contains("device/test: sync/sync failed"), "{err}");
            assert!(err.ends_with("failed sources: device/test\n"), "{err}");
        }
        Ok(String::from_utf8(output.stdout)?)
    }

    fn python_round_trip(&self) -> Result<()> {
        // Only this child needs the rclone executable. Use a fixed, distinct stamp
        // so the test never waits on or changes the host clock.
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/interop.py");
        let status = self
            .isolated(Path::new("python"))
            .env("PATH", env::var_os("PATH").ok_or("missing PATH")?)
            .args(["-I", "-B"])
            .arg(script)
            .status()?;
        assert!(status.success(), "Python interop failed: {status}");
        let search = ["backup", "search", "keep.tmp", "--source", "cloud/second"];
        assert_eq!(self.command(&search, 0)?, "current\n20000101-000000\n");
        fs::write(self.0.join("family/keep.tmp"), "updated again with Rust")?;
        self.command(&["backup", "--source", "cloud/second"], 0)?;
        let hits = self.command(&search, 0)?;
        let hits: Vec<_> = hits.lines().collect();
        assert_eq!(hits.len(), 3);
        assert_eq!(&hits[..2], ["current", "20000101-000000"]);
        let base = self.0.join("nas/homes/bob/backups/cloud/second");
        assert_eq!(
            fs::read_to_string(base.join("versions").join(hits[2]).join("keep.tmp"))?,
            "Python update"
        );
        assert_eq!(
            fs::read_to_string(base.join("current/keep.tmp"))?,
            "updated again with Rust"
        );
        println!("Rust → Python → Rust round trip passed");
        Ok(())
    }

    fn check_pruning(&self, settings: &str, versions: &Path) -> Result<()> {
        // Fixed dates keep this independent of the current time and time zone.
        for name in [
            "19990101-000000",
            "20010101-000000",
            "20260230-123456",
            "manual",
        ] {
            fs::create_dir_all(versions.join(name))?;
            fs::write(versions.join(name).join("item"), "snapshot")?;
        }
        fs::write(versions.join("19980101-000000"), "regular file")?;
        fs::create_dir(versions.join("90000101-000000"))?;
        fs::create_dir_all(versions.join("90010101-000000/child"))?;
        let config = self.0.join("mynas.conf");
        let backup = ["backup", "--source", "device/test"];
        fs::write(&config, format!("{settings}NAS_PRUNE_COUNT=4\n"))?;
        let output = self.command(&backup, 0)?;
        assert_eq!(
            output
                .lines()
                .filter(|s| s.starts_with("pruned:"))
                .collect::<Vec<_>>(),
            [
                "pruned: device/test 19990101-000000",
                "pruned: device/test 90000101-000000",
            ]
        );
        assert!(!versions.join("19990101-000000").exists());
        assert!(!versions.join("90000101-000000").exists());
        assert!(versions.join("20010101-000000/item").is_file());

        fs::write(&config, format!("{settings}NAS_PRUNE_AGE=1yr\n"))?;
        let output = self.command(&backup, 0)?;
        assert!(output.contains("pruned: device/test 20010101-000000"));
        assert!(!versions.join("20010101-000000").exists());
        assert!(versions.join("90010101-000000/child").is_dir());
        assert!(versions.join("19980101-000000").is_file());
        assert!(versions.join("20260230-123456/item").is_file());
        assert!(versions.join("manual/item").is_file());
        Ok(())
    }

    fn exercise(&self) -> Result<()> {
        let root = &self.0;
        for folder in [
            "rclone",
            "bin",
            "nas",
            "family",
            "local files",
            "device/test",
            "cloud/second",
        ] {
            fs::create_dir_all(root.join(folder))?;
        }
        fs::write(root.join("rclone/rclone.conf"), aliases(root))?;
        let settings =
            "NAS_HOME_PREFIX=homes\nSOURCES=device/test,cloud/second\nLOG_ENABLED=true\n";
        fs::write(root.join("mynas.conf"), settings)?;
        fs::write(
            root.join("device/test/config.conf"),
            "OWNER=Alice\nNAS_ACCOUNT=alice\nNAS_REMOTE=nas:\nSOURCE_PATH=~/local files\n",
        )?;
        fs::write(
            root.join("cloud/second/config.conf"),
            "OWNER=Bob\nNAS_ACCOUNT=bob\nNAS_REMOTE=nas:\nSOURCE_REMOTE=family:\n",
        )?;
        fs::write(root.join("device/test/excludes.txt"), "*.tmp\n")?;
        fs::write(root.join("cloud/second/excludes.txt"), "*.private\n")?;
        let input = root.join("local files");
        fs::write(input.join("sample.txt"), "original")?;
        fs::write(input.join("skip.tmp"), "device only")?;
        fs::write(root.join("family/keep.tmp"), "public")?;
        fs::write(root.join("family/skip.private"), "private")?;
        self.command(&["backup", "--all"], 0)?;
        let first = root.join("nas/homes/alice/backups/device/test");
        let second = root.join("nas/homes/bob/backups/cloud/second/current");
        assert_eq!(
            fs::read_to_string(first.join("current/sample.txt"))?,
            "original"
        );
        assert!(!first.join("current/skip.tmp").exists());
        assert_eq!(fs::read_to_string(second.join("keep.tmp"))?, "public");
        assert!(!second.join("skip.private").exists());
        let list = ["backup", "list", "--source", "device/test"];
        assert_eq!(self.command(&list, 0)?, "no versions\n");

        fs::write(input.join("sample.txt"), "a much longer update")?;
        self.command(&["backup", "--source", "device/test"], 0)?;
        let stamp = self.command(&list, 0)?;
        let stamp = stamp.trim();
        assert_eq!(stamp.len(), 15);
        let old = first.join("versions").join(stamp).join("sample.txt");
        assert_eq!(fs::read_to_string(&old)?, "original");
        let search = |path: &str, code| {
            self.command(&["backup", "search", path, "--source", "device/test"], code)
        };
        assert_eq!(search("sample.txt", 0)?, format!("current\n{stamp}\n"));
        assert_eq!(search("unknown", 1)?, "not found: unknown\n");
        search("../escape", 2)?;
        if env::var_os("MYNAS_TEST_INTEROP").is_some() {
            self.python_round_trip()?;
        }

        let bob = second.parent().unwrap().join("versions");
        let saved = bob.join("19980101-000000");
        fs::create_dir_all(&saved)?;
        fs::write(saved.join("item"), "other source")?;
        fs::create_dir(bob.join("manual"))?;
        self.check_pruning(settings, &first.join("versions"))?;
        assert!(saved.join("item").is_file());

        // Force a real transfer failure. Only Bob's successful sync may prune.
        fs::write(
            root.join("mynas.conf"),
            format!("{settings}NAS_PRUNE_COUNT=0\n"),
        )?;
        fs::rename(first.join("current"), first.join("saved"))?;
        fs::write(first.join("current"), "not a directory")?;
        fs::write(root.join("family/after.txt"), "still ran")?;
        let output = self.command(&["backup", "--all"], 1)?;
        assert!(output.contains("ok: family: -> nas:homes/bob/backups/cloud/second/current"));
        assert!(output.contains("pruned: cloud/second 19980101-000000"));
        assert!(!output.contains("pruned: device/test"));
        assert!(bob.join("manual").is_dir());
        assert_eq!(fs::read_dir(&bob)?.count(), 1);
        assert_eq!(fs::read_to_string(second.join("after.txt"))?, "still ran");
        assert_eq!(fs::read_to_string(&old)?, "original");

        let log = if cfg!(target_os = "macos") {
            root.join("Library/Logs/mynas/mynas.log")
        } else {
            root.join("state/mynas/mynas.log")
        };
        let history = fs::read_to_string(&log)?;
        assert!(history.contains("pruned 90000101-000000"));
        assert!(history.contains("backup sync started for device/test"));
        assert!(history.contains("backup sync finished (exit=0) for device/test"));
        assert!(history.contains("backup list finished (exit=0) for device/test"));
        assert!(history.contains("backup search matches: 2"));
        let (_, after) = history
            .split_once("backup sync failed for device/test: sync/sync failed")
            .expect("missing RPC failure in log");
        assert!(after.contains("backup sync finished (exit=0) for cloud/second"));
        assert!(after.contains("pruned 19980101-000000"));
        fs::write(
            root.join("mynas.conf"),
            settings.replace("LOG_ENABLED=true", "LOG_ENABLED=false"),
        )?;
        self.command(&["backup", "--source", "cloud/second"], 0)?;
        assert_eq!(fs::read_to_string(log)?, history);
        Ok(())
    }
}
