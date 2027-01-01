//! Local CLI contracts retained from the Python/Rust comparison suite.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Home(PathBuf);

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for item in fs::read_dir(root).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            files.extend(snapshot(&path));
            files.insert(path, Vec::new());
        } else {
            files.insert(path.clone(), fs::read(path).unwrap());
        }
    }
    files
}

impl Home {
    fn new(name: &str) -> Self {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/rust");
        fs::create_dir_all(&scratch).unwrap();
        let dir = scratch
            .canonicalize()
            .unwrap()
            .join(format!("family's files {}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let home = Self(dir);
        home.write(
            "mynas.conf",
            "NAS_HOME=home/\n\
            SOURCES=cloud/alice, device/mac,cloud/bob\n\
            NAS_PRUNE_COUNT=0\nNAS_PRUNE_AGE=6mo\nLOG_ENABLED=true\nLOG_VERBOSITY=2\n",
        );
        for (id, owner, origin) in [
            ("cloud/alice", "alice", "SOURCE_REMOTE=alice-drive:"),
            ("device/mac", "bob", "SOURCE_PATH=~\nEXCLUDE_TEMPLATE=macos"),
            ("cloud/bob", "bob", "SOURCE_REMOTE=bob_drive:"),
        ] {
            home.write(
                &format!("{id}/config.conf"),
                &format!("OWNER={owner}\nNAS_REMOTE=nas-{owner}:\n{origin}\n"),
            );
            home.write(&format!("{id}/excludes.txt"), "*.tmp\n");
        }
        for file in [
            "templates/macos/excludes.txt",
            "device/spare/excludes.txt",
            "cloud/partial/config.conf",
            "cloud/hidden/.DS_Store",
            "cloud/ignored name/config.conf",
            "device/old/config",
            "device/old/excludes",
        ] {
            home.write(file, "");
        }
        home.write("device/spare/config.conf", "invalid but inactive");
        home
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join("settings/mynas").join(name)
    }
    fn write(&self, name: &str, text: &str) {
        let file = self.path(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fn run(&self, args: &str, code: i32) -> (String, String) {
        self.run_with_remotes(args, code, Path::new("/dev/null"))
    }

    fn run_with_remotes(&self, args: &str, code: i32, remotes: &Path) -> (String, String) {
        let before = snapshot(&self.0);
        let output = Command::new(env!("CARGO_BIN_EXE_mynas"))
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("settings"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("RCLONE_CONFIG", remotes)
            .env("PATH", self.0.join("empty"))
            .args(args.split_whitespace())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args}: {output:?}");
        assert_eq!(before, snapshot(&self.0), "{args} changed local files");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            !stderr.contains("MyNas ") && !stderr.contains('\x1b'),
            "{stderr}"
        );
        (String::from_utf8(output.stdout).unwrap(), stderr)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn discovery_and_checks() {
    let h = Home::new("discovery");
    let list = "Backups
  cloud/alice
  device/mac
  cloud/bob
  device/spare (inactive)
warning device/old: missing config.conf, excludes.txt
warning cloud/partial: missing excludes.txt
";
    for cmd in ["list", "backup"] {
        assert_eq!(h.run(cmd, 0), (list.into(), String::new()));
    }
    for cmd in ["check", "--config settings/mynas/mynas.conf check"] {
        let (out, err) = h.run(cmd, 0);
        assert!(err.is_empty());
        let lines: Vec<_> = out.lines().collect();
        assert!(lines[2].starts_with("ok      cloud/alice "));
        assert_eq!(lines[3], "ok      .../excludes.txt");
        assert!(lines[4].starts_with("ok      device/mac "));
        assert_eq!(
            &lines[5..7],
            [
                "ok      templates/macos/excludes.txt",
                "ok      .../excludes.txt"
            ]
        );
        assert!(lines[7].starts_with("ok      cloud/bob "));
        assert_eq!(
            &lines[8..],
            [
                "ok      .../excludes.txt",
                "",
                "warn    device/spare (inactive)",
                "warning device/old: missing config.conf, excludes.txt",
                "warning cloud/partial: missing excludes.txt"
            ]
        );
    }
    assert_eq!(h.run("--config missing check", 1).0, "missing missing\n");
    assert_eq!(
        h.run("--config missing list", 2).1,
        "config not found: missing\n"
    );
}

#[test]
fn destinations_and_selection() {
    let h = Home::new("plans");
    h.write(
        "cloud/alice/config.conf",
        "OWNER=Family photos\nNAS_REMOTE=nas-alice:\nSOURCE_REMOTE=alice-drive:\n",
    );
    let (plan, err) = h.run("backup --all --dry-run", 0);
    assert!(err.is_empty());
    assert_eq!(plan.lines().count(), 3);
    assert_eq!(plan.matches("--exclude-from").count(), 4);
    assert_eq!(plan.matches("--exclude /").count(), 1);
    assert!(plan.contains(r#"family'"'"'s files"#));
    for (line, base) in plan.lines().zip([
        "nas-alice:home/backups/cloud/alice",
        "nas-bob:home/backups/device/mac",
        "nas-bob:home/backups/cloud/bob",
    ]) {
        let (_, tail) = line
            .split_once(&format!("{base}/current --backup-dir {base}/versions/"))
            .unwrap();
        let stamp = tail.split_whitespace().next().unwrap();
        assert_eq!(stamp.len(), 15);
        assert!(stamp.bytes().enumerate().all(|(i, b)| if i == 8 {
            b == b'-'
        } else {
            b.is_ascii_digit()
        }));
        assert!(line.ends_with(" -vv"));
    }
    let (selected, _) = h.run(
        "backup --source=cloud/bob --dry-run --source cloud/alice",
        0,
    );
    assert_eq!(
        selected
            .lines()
            .map(|l| l.split_whitespace().nth(2).unwrap())
            .collect::<Vec<_>>(),
        ["alice-drive:", "bob_drive:"]
    );
    for cmd in ["backup --dry-run", "-v backup --dry-run -v"] {
        let (out, err) = h.run(cmd, 2);
        assert!(out.is_empty());
        assert_eq!(
            err,
            "Please specify --all or --source <ID>.\n\
            Run 'mynas list' to see available sources.\n"
        );
    }
    for cmd in [
        "backup --dry-run --source device/spare",
        "backup --dry-run --all --source device/mac",
        "backup --dry-run --source cloud/alice --source cloud/alice",
        "backup --source cloud/alice --source=device/spare",
    ] {
        assert!(h.run(cmd, 2).0.is_empty());
    }
    h.write(
        "mynas.conf",
        "NAS_HOME=home
SOURCES=
    cloud/bob
    # device/mac

    cloud/alice
LOG_VERBOSITY=1
",
    );
    assert!(
        h.run("list", 0)
            .0
            .starts_with("Backups\n  cloud/bob\n  cloud/alice\n  device/mac (inactive)\n")
    );
    let plan = h.run("backup --all --dry-run", 0).0;
    assert_eq!(plan.lines().count(), 2);
    assert!(plan.starts_with("rclone sync bob_drive:"));
    assert!(plan.lines().all(|line| line.ends_with(" -v")));
    h.run("backup --dry-run --source device/mac", 2);
    h.write("mynas.conf", "NAS_HOME=home\nSOURCES=device/mac\n");
    let plan = h.run("backup --all --dry-run", 0).0;
    assert!(!plan.contains("--exclude /"));
    assert!(plan.ends_with("--create-empty-src-dirs\n"));
}

#[test]
fn main_settings() {
    let h = Home::new("settings");
    for (contents, status) in [
        ("NAS_HOME=home\nSOURCES=cloud/alice\nLOG_ENABLED=", 0),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice", 0),
        ("NAS_HOME=home\nSOURCES=\n    # cloud/alice", 1),
        (
            "NAS_HOME=home\nSOURCES=\n    cloud/alice\n    cloud/alice",
            1,
        ),
        ("NAS_HOME=home\nSOURCES=\n    cloud/../alice", 1),
        ("NAS_HOME=home\nSOURCES=\ncloud/alice", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice,cloud/bob", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice,", 1),
        ("NAS_HOME=home\nSOURCES=cloud/alice\n    cloud/bob", 1),
        (
            "NAS_HOME=home\nSOURCES=\n    cloud/alice\nSOURCES=cloud/bob",
            1,
        ),
        (
            "NAS_HOME=home\nSOURCES=\n    cloud/alice\nLOG_ENABLED=\n    cloud/bob",
            1,
        ),
        ("NAS_HOME=home\nSOURCES=device/mac,device/mac", 1),
        ("NAS_HOME=home\nSOURCES=cloud/../alice", 1),
        ("NAS_HOME_PREFIX=homes\nSOURCES=device/mac", 1),
        ("NAS_HOME=../home\nSOURCES=device/mac", 1),
        ("NAS_HOME=nas:home\nSOURCES=device/mac", 1),
        ("NAS_HOME=home\nSOURCES=device/mac\nLOG_VERBOSITY=3", 1),
        ("SOURCES=cloud/alice\nSOURCES=device/mac", 1),
        ("sources=cloud/alice", 1),
        ("bad line", 1),
        ("", 1),
        ("NAS_HOME=home\nSOURCES=device/mac\nLOG_VERBOSITY=-1", 1),
        ("NAS_HOME=home\nSOURCES=device/mac\nLOG_ENABLED=maybe", 1),
    ] {
        h.write("mynas.conf", contents);
        h.run("check", status);
    }
}

#[test]
fn bad_profiles_and_missing_files() {
    let h = Home::new("profiles");
    for (id, settings) in [
        (
            "cloud/alice",
            &[
                "NAS_ACCOUNT=alice",
                "NAS_REMOTE=nas:path",
                "SOURCE_REMOTE=nas-alice:",
                "OWNER=",
                "EXCLUDE_TEMPLATE=macos",
                "INVALID=value",
            ][..],
        ),
        (
            "device/mac",
            &[
                "SOURCE_PATH=relative",
                "SOURCE_PATH=~/absent",
                "EXCLUDE_TEMPLATE=../other",
            ][..],
        ),
    ] {
        let file = format!("{id}/config.conf");
        let orig = fs::read_to_string(h.path(&file)).unwrap();
        for setting in settings {
            let key = setting.split_once('=').unwrap().0;
            let rest = orig
                .lines()
                .filter(|l| !l.starts_with(key))
                .collect::<Vec<_>>()
                .join("\n");
            h.write(&file, &format!("{rest}\n{setting}"));
            assert!(h.run("check", 1).0.contains(&format!("invalid {id}")));
            h.run(&format!("backup --dry-run --source={id}"), 2);
        }
        h.write(&file, &orig);
    }
    for file in [
        "device/mac/excludes.txt",
        "templates/macos/excludes.txt",
        "cloud/alice/config.conf",
    ] {
        let path = h.path(file);
        let orig = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        h.run("check", 1);
        let (out, err) = h.run("backup --all --dry-run", 2);
        assert_eq!(out.matches("rclone sync ").count(), 2);
        assert!(err.contains("failed sources:"));
        fs::write(path, orig).unwrap();
    }
    for file in ["config.conf", "excludes.txt"] {
        let path = h.path("cloud/alice").join(file);
        fs::rename(&path, path.with_extension("")).unwrap();
    }
    fs::remove_file(h.path("device/mac/excludes.txt")).unwrap();
    let (out, err) = h.run("backup --all --dry-run", 2);
    assert!(out.starts_with("rclone sync bob_drive:"));
    assert!(err.ends_with("failed sources: cloud/alice, device/mac\n"));
}

#[test]
fn notification_events_without_config() {
    let h = Home::new("events");
    fs::remove_file(h.path("mynas.conf")).unwrap();
    assert!(h.run("events", 0).0.contains("No events"));
    h.run("events --bogus", 2);
    h.run("events --all --all", 2);
    let dir = h.0.join("state/mynas");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mynas.log");
    let at = "2026-12-31T12:00:00+01:00";
    let event =
        |name: &str| format!("{at} notification hammerspoon://mynas?event={name} open accepted\n");
    let old = event("idle");
    let start = event("running&count=2");
    let busy = event("busy");
    let end = event("failed&count=2&ok=1&seconds=5");
    let check = event("check&count=1");
    let log = format!(
        "{at} session old begin\n{old}{at} session old end\n{start}{at} session new begin\n{busy}{at} session new end\n{end}{check}"
    );
    fs::write(
        &path,
        [b"rclone noise \xff\n".as_slice(), log.as_bytes()].concat(),
    )
    .unwrap();
    let session = format!(
        "{at} Backup started: 2 selected\n{at} Skipped: another transfer is running\n{at} Backup failed: 1/2 successful in 0:05\n"
    );
    assert_eq!(h.run("events", 0).0, session);
    assert_eq!(
        h.run("events --all", 0).0,
        format!("{at} No backups due\n{session}{at} Check completed: 1 due\n")
    );
    fs::write(&path, format!("{log}{at} session manual begin\n")).unwrap();
    assert!(h.run("events", 0).0.contains("No events"));
    fs::write(
        &path,
        format!("{log}{start}{at} session live begin\n{busy}"),
    )
    .unwrap();
    assert_eq!(
        h.run("events", 0).0,
        format!("{at} Backup started: 2 selected\n{at} Skipped: another transfer is running\n")
    );
    fs::write(&path, format!(
        "{log}{at} session current begin\n{at} event current Backup started\n{at} event - Schedule check started\n{at} diagnostic notification failed: unavailable\n{at} event current device/mac started\n"
    )).unwrap();
    assert_eq!(
        h.run("events", 0).0,
        format!("{at} Backup started\n{at} device/mac started\n")
    );
    let all = h.run("events --all", 0).0;
    assert!(all.contains("Schedule check started"));
    assert!(!all.contains("notification") && !all.contains("hammerspoon"));
}

#[test]
fn session_history_without_config() {
    let h = Home::new("summary");
    assert_eq!(h.run("summary --json", 0).0.trim(), "null");
    assert_eq!(h.run("summary --json --all", 0).0.trim(), "[]");
    fs::remove_file(h.path("mynas.conf")).unwrap();
    assert_eq!(h.run("summary", 0).0, "No backup sessions found.\n");
    let dir = h.0.join("state/mynas");
    fs::create_dir_all(&dir).unwrap();
    let mut data = b"rclone noise \xff\n".to_vec();
    data.extend_from_slice(include_bytes!("../../../fixtures/sessions.log"));
    fs::write(dir.join("mynas.log"), data).unwrap();
    let json = |args: &str| serde_json::from_str::<serde_json::Value>(&h.run(args, 0).0).unwrap();
    let all = json("summary --all --json");
    assert_eq!(all.as_array().unwrap().len(), 4);
    assert_eq!(all[0]["inferred"], true);
    assert_eq!(all[0]["duration_seconds"], 10);
    assert_eq!(json("summary --json --date 20261227")[0], all[0]);
    assert_eq!(json("summary --session a --json"), all[2]);
    assert_eq!(json("summary --json"), all[3]);
    assert_eq!(all[3]["sources"][0]["status"], "INCOMPLETE");
    assert!(all[3]["stop"].is_null());
    let latest = h.run("summary", 0).0;
    assert!(
        latest.contains("cloud/b") && latest.contains("INCOMPLETE") && !latest.contains("cloud/a")
    );
    let dated = h.run("summary --date 20261227", 0).0;
    assert!(dated.contains("00:00:10") && dated.contains("estimated grouping"));
    assert!(dated.contains("1 succeeded, 1 failed") && !dated.contains("private details"));
    let listing = h.run("summary --list", 0).0;
    assert_eq!(listing.lines().count(), 5);
    let first = listing
        .lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    assert_eq!(h.run(&format!("summary --session {first}"), 0).0, dated);
    assert_eq!(
        h.run("summary --all", 0)
            .0
            .matches("Backup summary")
            .count(),
        4
    );
    let one = h.run("summary --session a", 0).0;
    assert!(one.contains("cloud/a") && one.contains("00:00:02") && !one.contains("cloud/b"));
    h.run("summary --date 20260230", 2);
    h.run("summary --session missing", 2);
}

#[test]
fn offline_schedule_and_doctor() {
    let h = Home::new("schedule");
    // This fixture checks that previews without logging make no filesystem changes.
    let base = fs::read_to_string(h.path("mynas.conf"))
        .unwrap()
        .replace("LOG_ENABLED=true", "LOG_ENABLED=false");
    h.write("mynas.conf", &base);
    let (_, error) = h.run("schedule --dry-run", 2);
    assert!(error.contains("no SCHEDULE_"));
    h.run("backup --all --dry-run", 0);
    h.write("mynas.conf", &format!("{base}SCHEDULE_SSID=secret-value\n"));
    let (report, _) = h.run("doctor --json", 1);
    let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(parsed["healthy"], false);
    assert!(!report.contains("secret-value"));
    assert!(report.contains("SCHEDULE_DEVICE_HOURS"));
    h.run("schedule --dry-run", 2);
    let file = include_str!("../../../fixtures/scheduled.mynas.conf")
        .replace("device/test,cloud/second", "cloud/alice,device/mac")
        .replace("LOG_ENABLED=true", "LOG_ENABLED=false");
    h.write("dev.mynas.conf", &file);
    let (output, _) = h.run(
        "--config settings/mynas/dev.mynas.conf schedule --dry-run --device-hours 5",
        0,
    );
    assert!(!output.contains("cloud/bob"));
    assert!(output.contains("settings/mynas/dev.mynas.conf"));
    h.run(
        "schedule --config settings/mynas/dev.mynas.conf --dry-run",
        2,
    );
    assert!(output.contains("Due since") && output.contains("Last run took"));
    for (name, interval) in [("device/mac", "5h"), ("cloud/alice", "24h")] {
        let line = output.lines().find(|line| line.starts_with(name)).unwrap();
        assert_eq!(
            line.split_whitespace().collect::<Vec<_>>(),
            [name, "—", "—", "—", interval]
        );
    }
    h.run("schedule --run --dry-run", 2);
    h.run("schedule --dry-run --run", 2);
    h.run("schedule --ssid Home --ssid Away", 2);
}

#[test]
fn configuration_report_only_shows_active_mynas_settings() {
    let h = Home::new("config-report");
    h.write("cloud/alice/config.conf", "OWNER=alice\nNAS_REMOTE=nas-alice:\nSOURCE_REMOTE=alice-drive:\n# private note\nTOKEN=secret\n");
    let (text, _) = h.run("config", 0);
    assert!(text.contains("SOURCES=\n    cloud/alice\n    device/mac\n    cloud/bob"));
    assert!(text.contains("SOURCE_REMOTE=alice-drive:"));
    assert!(text.contains("EXCLUDE_TEMPLATE=macos"));
    for private in ["secret", "private note", "device/spare"] {
        assert!(!text.contains(private));
    }
}

#[cfg(unix)]
#[test]
fn doctor_recognizes_a_symlinked_installation() {
    let h = Home::new("linked-cli");
    let bin = h.0.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let link = bin.join("mynas");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_mynas"), &link).unwrap();
    let output = Command::new(link)
        .env_clear()
        .env("HOME", &h.0)
        .env("PATH", bin)
        .env("XDG_CONFIG_HOME", h.0.join("settings"))
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for name in ["installation", "path"] {
        assert!(
            report["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| { f["component"] == name && f["level"] == "ok" }),
            "{report}"
        );
    }
}

#[test]
fn doctor_checks_ssh_files_without_printing_secrets() {
    let h = Home::new("ssh");
    let remotes = h.0.join("selected.conf");
    fs::write(&remotes, "[nas-alice]\ntype = sftp\nhost = nas.local\nkey_file = ~/key\nknown_hosts_file = ~/hosts\npass = never-print\n[nas-bob]\ntype = local\n[alice-drive]\ntype = drive\ntoken = never-print\n[bob_drive]\ntype = drive\n").unwrap();
    fs::write(h.0.join("key"), "never-print").unwrap();
    let (report, _) = h.run_with_remotes("doctor --json", 1, &remotes);
    assert!(!report.contains("never-print"));
    let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert!(
        parsed["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["component"] == "known_hosts_file" && f["level"] == "error")
    );
    fs::write(h.0.join("hosts"), "other.local ssh-ed25519 never-print").unwrap();
    let (report, _) = h.run_with_remotes("doctor --json", 1, &remotes);
    assert!(report.contains("missing entry for nas.local"));
    assert!(!report.contains("never-print"));
    fs::write(
        h.0.join("hosts"),
        "other.local,nas.local ssh-ed25519 never-print",
    )
    .unwrap();
    let (output, _) =
        h.run_with_remotes("doctor", i32::from(!cfg!(feature = "librclone")), &remotes);
    assert!(!output.contains("never-print"));
}

#[test]
fn doctor_compares_an_explicit_release_offline() {
    use serde_json::{Value, json};
    let h = Home::new("release");
    let (manifest, _) = h.run("manifest", 0);
    let mut doc: Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(
        doc["components"]["mynas-cli"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    let remotes = h.0.join("local.conf");
    fs::write(&remotes, "[nas-alice]\ntype=local\n[nas-bob]\ntype=local\n[alice-drive]\ntype=local\n[bob_drive]\ntype=local\n").unwrap();
    let check = |doc: &Value, code| {
        fs::write(h.0.join("release.json"), doc.to_string()).unwrap();
        let (output, _) =
            h.run_with_remotes("doctor --manifest release.json --json", code, &remotes);
        serde_json::from_str::<Value>(&output).unwrap()
    };
    let component = |report: &Value, name: &str| {
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["component"] == name)
            .unwrap()
            .clone()
    };
    let missing_lib = i32::from(!cfg!(feature = "librclone"));
    let report = check(&doc, missing_lib);
    assert_eq!(component(&report, "mynas-core")["status"], "current");
    assert_eq!(
        component(&report, "librclone")["status"],
        if missing_lib == 1 {
            "missing"
        } else {
            "current"
        }
    );
    if cfg!(target_os = "macos") {
        let optional = component(&report, "MyNas.spoon");
        assert_eq!(optional["status"], "missing");
        assert_eq!(optional["required"], false);
        assert_eq!(optional["level"], "ok");
        let folder = h.0.join(".hammerspoon/Spoons/MyNas.spoon");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("init.lua"),
            "version = \"9.0.0\",\nerror('must never execute')",
        )
        .unwrap();
        let report = check(&doc, missing_lib);
        assert_eq!(component(&report, "MyNas.spoon")["level"], "warning");
    }
    let (series, patch) = env!("CARGO_PKG_VERSION").rsplit_once('.').unwrap();
    for name in ["mynas-cli", "mynas-core"] {
        doc["components"][name]["version"] =
            json!(format!("{series}.{}", patch.parse::<u32>().unwrap() + 1));
    }
    let report = check(&doc, missing_lib);
    assert_eq!(component(&report, "mynas-cli")["status"], "outdated");
    for name in ["mynas-cli", "mynas-core"] {
        doc["components"][name]["version"] = json!("99.0.0");
    }
    let report = check(&doc, 1);
    assert_eq!(component(&report, "mynas-core")["status"], "incompatible");
    doc["arch"] = json!("other");
    assert_eq!(component(&check(&doc, 1), "manifest")["level"], "error");
    let (output, _) = h.run_with_remotes("doctor --json --manifest missing.json", 1, &remotes);
    assert!(output.contains("missing manifest file"));
    fs::write(h.0.join("bad.json"), "never-print").unwrap();
    let (output, _) = h.run_with_remotes("doctor --manifest bad.json", 1, &remotes);
    assert!(output.contains("invalid manifest JSON") && !output.contains("never-print"));
}

#[test]
fn redirected_commands_keep_hints_out_of_diagnostics() {
    let h = Home::new("installation-hints");
    for arg in ["--version", "--help", "manifest"] {
        assert!(h.run(arg, 0).1.is_empty());
    }
    assert!(h.run("--invalid", 2).1.contains("--invalid"));
}

#[test]
fn doctor_compares_alternate_copies() {
    let h = Home::new("installation-comparison");
    let installed = h.0.join(".local/bin/mynas");
    let executable = Path::new(env!("CARGO_BIN_EXE_mynas"));
    let compare = |program: &Path| {
        let output = Command::new(program)
            .env_clear()
            .env("HOME", &h.0)
            .args(["doctor", "--json"])
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["component"] == "installation")
            .unwrap()["detail"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(compare(executable), "No installation found");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::copy(executable, &installed).unwrap();
    assert_eq!(compare(&installed), "Installed");
    assert_eq!(compare(executable), "Other copy, same version");
    fs::write(&installed, "mynas-cli 0.1.9\n").unwrap();
    assert_eq!(compare(executable), "Newer than installed 0.1.9");
    fs::write(&installed, "mynas-cli 99.0.0\n").unwrap();
    assert_eq!(compare(executable), "Older than installed 99.0.0");
    fs::write(&installed, "unrecognized").unwrap();
    assert_eq!(compare(executable), "Cannot verify installation");
}
