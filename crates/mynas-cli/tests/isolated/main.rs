//! Real CLI exit codes in a child with private local aliases and no executable search path.
mod cli;
mod logging;
mod schedule;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<ExitCode> {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/rust");
    fs::create_dir_all(&scratch)?;
    let scratch = scratch.canonicalize()?;

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let root = scratch.join(format!("backup-{}-{nonce}", process::id()));
    fs::create_dir(&root)?;
    let fixture = Fixture(root);
    fixture.exercise()?;
    logging::check(&fixture)?;
    schedule::check(&fixture)?;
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
    fn check_existing_history(&self) -> Result<()> {
        // Model a pre-migration snapshot with a fixed, distinct timestamp.
        let base = self.0.join("nas/home/backups/cloud/second");
        let old = base.join("versions/20000101-000000");
        fs::create_dir_all(&old)?;
        fs::rename(base.join("current/keep.tmp"), old.join("keep.tmp"))?;
        fs::write(base.join("current/keep.tmp"), "legacy update")?;
        let search = ["backup", "search", "keep.tmp", "--source", "cloud/second"];
        assert_eq!(self.command(&search, 0)?, "current\n20000101-000000\n");
        fs::write(self.0.join("family/keep.tmp"), "updated again with Rust")?;
        self.command(&["backup", "--source", "cloud/second"], 0)?;
        let hits = self.command(&search, 0)?;
        let hits: Vec<_> = hits.lines().collect();
        assert_eq!(hits.len(), 3);
        assert_eq!(&hits[..2], ["current", "20000101-000000"]);
        assert_eq!(fs::read_to_string(old.join("keep.tmp"))?, "public");
        assert_eq!(
            fs::read_to_string(base.join("versions").join(hits[2]).join("keep.tmp"))?,
            "legacy update"
        );
        assert_eq!(
            fs::read_to_string(base.join("current/keep.tmp"))?,
            "updated again with Rust"
        );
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
        // A different default file proves the CLI honors RCLONE_CONFIG.
        fs::write(root.join("rclone/rclone.conf"), "")?;
        fs::write(root.join("selected.conf"), aliases(root))?;
        let settings = "NAS_HOME=home\nSOURCES=device/test,cloud/second\nLOG_ENABLED=true\n";
        fs::write(root.join("mynas.conf"), settings)?;
        fs::write(
            root.join("device/test/config.conf"),
            "OWNER=Alice\nNAS_REMOTE=nas:\nSOURCE_PATH=~/local files\n",
        )?;
        fs::write(
            root.join("cloud/second/config.conf"),
            "OWNER=Bob\nNAS_REMOTE=nas:\nSOURCE_REMOTE=family:\n",
        )?;
        fs::write(root.join("device/test/excludes.txt"), "*.tmp\n")?;
        fs::write(root.join("cloud/second/excludes.txt"), "*.private\n")?;
        let input = root.join("local files");
        fs::write(input.join("sample.txt"), "original")?;
        fs::write(input.join("-dash.txt"), "literal filename")?;
        fs::write(input.join("skip.tmp"), "device only")?;
        fs::write(root.join("family/keep.tmp"), "public")?;
        fs::write(root.join("family/skip.private"), "private")?;
        assert_eq!(
            self.command(&["backup"], 0)?,
            "Backups\n  device/test\n  cloud/second\n"
        );
        let state = root.join("state/mynas");
        fs::create_dir_all(&state)?;
        let lock = fs::File::create(state.join("transfer.lock"))?;
        lock.try_lock()?;
        self.command(&["backup", "--all"], 75)?;
        self.command(&["backup", "--source", "device/test", "--json"], 75)?;
        self.command(&["summary"], 0)?;
        self.command(&["list"], 0)?;
        let preview = self.command(&["backup", "--dry-run", "--all"], 0)?;
        drop(lock);
        assert_eq!(preview.matches("rclone sync ").count(), 2);
        self.command(&["backup", "--all", "--source", "device/test"], 2)?;
        self.command(&["backup", "search", "--source", "device/test"], 2)?;
        for bad in ["device/test", "cloud/unknown"] {
            self.command(&["backup", "--source", "device/test", "--source", bad], 2)?;
        }
        assert_eq!(fs::read_dir(root.join("nas"))?.count(), 0);
        assert!(!root.join("state/mynas/mynas.log").exists());
        assert!(!root.join("Library/Logs/mynas/mynas.log").exists());
        // An unselected, incomplete profile must never run during a retry.
        fs::write(
            root.join("mynas.conf"),
            settings.replace("device/test,", "device/test,cloud/other,"),
        )?;
        let selected = |args: &[&str]| {
            let flags = ["--source", "cloud/second", "--source", "device/test"];
            self.command(&[args, &flags].concat(), 0)
        };
        let output = selected(&["backup"])?;
        assert!(output.find("device/test").unwrap() < output.find("cloud/second").unwrap());
        assert!(output.ends_with("2 succeeded, 0 failed\n"));
        assert_eq!(self.command(&["summary"], 0)?, output);
        assert_eq!(
            selected(&["backup", "list"])?,
            "device/test no versions\ncloud/second no versions\n"
        );
        assert_eq!(
            selected(&["backup", "search", "keep.tmp"])?,
            "cloud/second current\n"
        );
        fs::write(root.join("mynas.conf"), settings)?;
        let first = root.join("nas/home/backups/device/test");
        let second = root.join("nas/home/backups/cloud/second/current");
        assert_eq!(
            fs::read_to_string(first.join("current/sample.txt"))?,
            "original"
        );
        assert!(!first.join("current/skip.tmp").exists());
        assert_eq!(fs::read_to_string(second.join("keep.tmp"))?, "public");
        assert!(!second.join("skip.private").exists());
        let list = ["backup", "list", "--source", "device/test"];
        assert_eq!(self.command(&list, 0)?, "no versions\n");
        assert_eq!(
            self.command(&["backup", "list", "-vv"], 0)?,
            "device/test no versions\ncloud/second no versions\n"
        );
        assert_eq!(
            self.command(&["backup", "search", "keep.tmp"], 0)?,
            "cloud/second current\n"
        );
        assert_eq!(
            self.command(&["backup", "search", "unknown"], 1)?,
            "not found: unknown\n"
        );
        self.command(&["backup", "--source", "device/unlisted"], 2)?;

        fs::write(input.join("sample.txt"), "a much longer update")?;
        self.command(&["backup", "--source", "device/test"], 0)?;
        let stamp = self.command(&list, 0)?;
        let stamp = stamp.trim();
        assert_eq!(stamp.len(), 15);
        assert_eq!(
            self.command(&["backup", "list"], 0)?,
            format!("device/test {stamp}\ncloud/second no versions\n")
        );
        let old = first.join("versions").join(stamp).join("sample.txt");
        assert_eq!(fs::read_to_string(&old)?, "original");
        let search = |path: &str, code| {
            self.command(&["backup", "search", path, "--source", "device/test"], code)
        };
        assert_eq!(search("sample.txt", 0)?, format!("current\n{stamp}\n"));
        assert_eq!(search("unknown", 1)?, "not found: unknown\n");
        assert_eq!(
            self.command(
                &[
                    "backup",
                    "search",
                    "--source",
                    "device/test",
                    "--",
                    "-dash.txt"
                ],
                0
            )?,
            "current\n"
        );
        search("../escape", 2)?;
        self.check_existing_history()?;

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
        assert!(output.contains("FAILED"));
        assert!(output.ends_with("1 succeeded, 1 failed\n"));
        let summary = self.command(&["summary"], 0)?;
        assert!(output.ends_with(&summary));
        assert!(output.contains("pruned: cloud/second 19980101-000000"));
        assert!(!output.contains("pruned: device/test"));
        assert!(bob.join("manual").is_dir());
        assert_eq!(fs::read_dir(&bob)?.count(), 1);
        assert_eq!(fs::read_to_string(second.join("after.txt"))?, "still ran");
        assert_eq!(fs::read_to_string(&old)?, "original");

        let live = self.command(
            &[
                "backup",
                "--source",
                "device/test",
                "--source",
                "cloud/second",
                "--json",
            ],
            1,
        )?;
        let result: serde_json::Value = serde_json::from_str(&live)?;
        assert_eq!(result["sources"][0]["status"], "FAILED");
        assert_eq!(result["sources"][1]["status"], "OK");
        assert_eq!(live, self.command(&["summary", "--json"], 0)?);
        let summary = self.command(&["summary"], 0)?;
        let log = root.join("state/mynas/mynas.log");
        assert!(!root.join("Library/Logs/mynas/mynas.log").exists());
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
        let unlogged = self.command(&["backup", "--source", "cloud/second"], 0)?;
        assert!(unlogged.ends_with("1 succeeded, 0 failed\n"));
        assert_eq!(self.command(&["summary"], 0)?, summary);
        assert_eq!(fs::read_to_string(log)?, history);
        Ok(())
    }
}
