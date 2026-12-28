"""Exercise both local CLIs on the same disposable config without rclone."""

import json
import re
import shlex
import subprocess
import sys
from datetime import datetime
from pathlib import Path
from tempfile import TemporaryDirectory

import pytest

ROOT = Path(__file__).resolve().parents[1]
STAMP = "20261223-123456"


@pytest.fixture(scope="session")
def rust_cli():
    result = subprocess.run(
        ["cargo", "build", "--locked", "-p", "mynas-cli", "--message-format=json"],
        cwd=ROOT,
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    return next(
        item["executable"]
        for item in map(json.loads, result.stdout.splitlines())
        if item.get("executable") and item["target"]["name"] == "mynas"
    )


@pytest.fixture
def home():
    scratch = ROOT / "scratch/rust"
    scratch.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=scratch, prefix="family's files ") as tmp:
        root = Path(tmp).resolve()
        folder = root / "settings/mynas"
        folder.mkdir(parents=True)
        (folder / "mynas.conf").write_text(
            "# Family\nNAS_HOME=home/\nSOURCES=cloud/alice, device/mac,cloud/bob\n"
            "NAS_PRUNE_COUNT=0\nNAS_PRUNE_AGE=6mo\nLOG_ENABLED=true\nLOG_VERBOSITY=2\n"
        )
        for name, owner, origin in [
            ("cloud/alice", "alice", "SOURCE_REMOTE=alice-drive:"),
            ("device/mac", "bob", "SOURCE_PATH=~\nEXCLUDE_TEMPLATE=macos"),
            ("cloud/bob", "bob", "SOURCE_REMOTE=bob_drive:"),
        ]:
            profile = folder / name
            profile.mkdir(parents=True)
            (profile / "config.conf").write_text(
                f"OWNER={owner}\nNAS_REMOTE=nas-{owner}:\n{origin}\n"
            )
            (profile / "excludes.txt").write_text("*.tmp\n")
        for file in (
            "templates/macos/excludes.txt",
            "device/spare/config.conf",
            "device/spare/excludes.txt",
            "cloud/partial/config.conf",
            "cloud/hidden/.DS_Store",
            "cloud/ignored name/config.conf",
            "device/old/config",
            "device/old/excludes",
        ):
            target = folder / file
            target.parent.mkdir(parents=True, exist_ok=True)
            target.touch()
        yield root


def snapshot(root):
    return {p: p.read_bytes() if p.is_file() else None for p in root.rglob("*")}


def compare(home, rust_cli, args, expected):
    # The Python clock is fixed. Validate the Rust clock and compare the same second.
    python = [
        sys.executable,
        "-c",
        "from mynas import cli, backup; "
        f"backup.stamp = lambda: '{STAMP}'; "
        "raise SystemExit(cli.main())",
    ]
    env = {
        "HOME": str(home),
        "PATH": str(home / "empty"),
        "XDG_CONFIG_HOME": str(home / "settings"),
        "XDG_STATE_HOME": str(home / "state"),
        "PYTHONDONTWRITEBYTECODE": "1",
    }
    before = snapshot(home)
    results = []
    for command in [python, [rust_cli]]:
        result = subprocess.run(
            [*command, *args], cwd=home, env=env, text=True, capture_output=True, timeout=15
        )
        assert snapshot(home) == before
        assert result.returncode == expected, result
        out = result.stdout
        if "--dry-run" in args:
            for stamp in re.findall(r"/versions/(\d{8}-\d{6})", out):
                datetime.strptime(stamp, "%Y%m%d-%H%M%S")
                out = out.replace("/versions/" + stamp, "/versions/" + STAMP)
        results.append((out, result.stderr))
    assert results[0] == results[1]
    return results[0]


@pytest.mark.parametrize(
    "args,status",
    [
        (["list"], 0),
        (["backup"], 0),
        (["check"], 0),
        (["--config", "settings/mynas/mynas.conf", "check"], 0),
        (["backup", "--all", "--dry-run"], 0),
        (["-v", "backup", "--dry-run", "--source", "device/mac"], 0),
        (["backup", "--all", "--dry-run", "-vv"], 0),
        (["backup", "--dry-run", "--source", "device/spare"], 2),
        (["backup", "--dry-run", "--all", "--source", "device/mac"], 2),
        (["backup", "--dry-run", "--source", "cloud/alice", "--source", "cloud/alice"], 2),
        (["backup", "--source", "cloud/alice", "--source=device/spare"], 2),
        (["--config", "missing", "check"], 1),
        (["--config", "missing", "list"], 2),
    ],
)
def test_family(home, rust_cli, args, status):
    out, _ = compare(home, rust_cli, args, status)
    if args in (["list"], ["backup"]):
        assert out.splitlines() == [
            "Backups",
            "  cloud/alice",
            "  device/mac",
            "  cloud/bob",
            "  device/spare (inactive)",
            "warning device/old: missing config.conf, excludes.txt",
            "warning cloud/partial: missing excludes.txt",
        ]
    if args == ["backup", "--all", "--dry-run"]:
        assert out.count("rclone sync ") == 3
        assert out.count("--exclude-from") == 4
        assert out.count("--exclude /") == 1


@pytest.mark.parametrize("args", [["backup", "--dry-run"], ["-v", "backup", "--dry-run", "-v"]])
def test_dry_run_requires_selection(home, rust_cli, args):
    out, err = compare(home, rust_cli, args, 2)
    assert out == ""
    assert err.splitlines() == [
        "Please specify --all or --source <ID>.",
        "Run 'mynas list' to see available sources.",
    ]


def test_check_groups_files_and_reports_unlisted_sources(home, rust_cli):
    root = home / "settings/mynas"
    # This profile is complete but cannot be parsed. It must stay display-only.
    (root / "device/spare/config.conf").write_text("invalid setting")
    out, _ = compare(home, rust_cli, ["check"], 0)
    lines = out.splitlines()
    assert lines[2].startswith("ok      cloud/alice ")
    assert lines[3] == "ok      .../excludes.txt"
    assert lines[4].startswith("ok      device/mac ")
    assert lines[5:7] == [
        "ok      templates/macos/excludes.txt",
        "ok      .../excludes.txt",
    ]
    assert lines[7].startswith("ok      cloud/bob ")
    assert lines[8:] == [
        "ok      .../excludes.txt",
        "",
        "warn    device/spare (inactive)",
        "warning device/old: missing config.conf, excludes.txt",
        "warning cloud/partial: missing excludes.txt",
    ]


def test_destination_uses_remote_home_and_ignores_owner_label(home, rust_cli):
    root = home / "settings/mynas"
    profile = root / "cloud/alice/config.conf"
    profile.write_text(profile.read_text().replace("OWNER=alice", "OWNER=Family photos"))
    plan, _ = compare(home, rust_cli, ["backup", "--all", "--dry-run"], 0)
    for line, remote, source in zip(
        plan.splitlines(),
        ["nas-alice:", "nas-bob:", "nas-bob:"],
        ["cloud/alice", "device/mac", "cloud/bob"],
        strict=True,
    ):
        base = f"{remote}home/backups/{source}"
        assert shlex.split(line)[3:6] == [
            f"{base}/current",
            "--backup-dir",
            f"{base}/versions/{STAMP}",
        ]


def test_preview_only_selected_sources_in_config_order(home, rust_cli):
    args = ["backup", "--source=cloud/bob", "--dry-run", "--source", "cloud/alice"]
    out, _ = compare(home, rust_cli, args, 0)
    assert [line.split()[2] for line in out.splitlines()] == ["alice-drive:", "bob_drive:"]


def test_multiline_sources_preserve_order_and_skip_comments(home, rust_cli):
    path = home / "settings/mynas/mynas.conf"
    path.write_text(
        "NAS_HOME=home\nSOURCES=\n    cloud/bob\n    # device/mac\n\n"
        "    cloud/alice\nLOG_VERBOSITY=1\n"
    )
    listing, _ = compare(home, rust_cli, ["list"], 0)
    assert listing.splitlines()[1:4] == ["  cloud/bob", "  cloud/alice", "  device/mac (inactive)"]
    plan, _ = compare(home, rust_cli, ["backup", "--all", "--dry-run"], 0)
    assert [line.split()[2] for line in plan.splitlines()] == ["bob_drive:", "alice-drive:"]
    assert all(line.endswith(" -v") for line in plan.splitlines())
    compare(home, rust_cli, ["backup", "--source", "device/mac", "--dry-run"], 2)


@pytest.mark.parametrize(
    "contents,status",
    [
        ("NAS_HOME=home\nSOURCES=cloud/alice\nLOG_ENABLED=", 0),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice", 0),
        ("NAS_HOME=home\nSOURCES=\n    # cloud/alice", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice\n    cloud/alice", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/../alice", 1),
        ("NAS_HOME=home\nSOURCES=\ncloud/alice", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice,cloud/bob", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice,", 1),
        ("NAS_HOME=home\nSOURCES=cloud/alice\n    cloud/bob", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice\nSOURCES=cloud/bob", 1),
        ("NAS_HOME=home\nSOURCES=\n    cloud/alice\nLOG_ENABLED=\n    cloud/bob", 1),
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
    ],
)
def test_main_settings(home, rust_cli, contents, status):
    (home / "settings/mynas/mynas.conf").write_text(contents)
    compare(home, rust_cli, ["check"], status)


@pytest.mark.parametrize(
    "file",
    [
        "device/mac/excludes.txt",
        "templates/macos/excludes.txt",
        "cloud/alice/config.conf",
    ],
)
def test_missing_input(home, rust_cli, file):
    (home / "settings/mynas" / file).unlink()
    compare(home, rust_cli, ["check"], 1)
    out, err = compare(home, rust_cli, ["backup", "--all", "--dry-run"], 2)
    assert out.count("rclone sync ") == 2
    assert "failed sources:" in err


@pytest.mark.parametrize(
    "setting",
    [
        "NAS_ACCOUNT=alice",
        "NAS_REMOTE=nas:path",
        "SOURCE_REMOTE=nas-alice:",
        "OWNER=",
        "EXCLUDE_TEMPLATE=macos",
        "INVALID=value",
    ],
)
def test_invalid_profile(home, rust_cli, setting):
    path = home / "settings/mynas/cloud/alice/config.conf"
    key = setting.split("=")[0]
    lines = [s for s in path.read_text().splitlines() if not s.startswith(key + "=")]
    path.write_text("\n".join([*lines, setting]))
    compare(home, rust_cli, ["check"], 1)


@pytest.mark.parametrize(
    "setting",
    ["SOURCE_PATH=relative", "SOURCE_PATH=~/absent", "EXCLUDE_TEMPLATE=../other"],
)
def test_invalid_device(home, rust_cli, setting):
    path = home / "settings/mynas/device/mac/config.conf"
    key = setting.split("=")[0]
    lines = [s for s in path.read_text().splitlines() if not s.startswith(key + "=")]
    path.write_text("\n".join([*lines, setting]))
    compare(home, rust_cli, ["check"], 1)
    compare(home, rust_cli, ["backup", "--dry-run", "--source=device/mac"], 2)


def test_no_fallback_to_old_names(home, rust_cli):
    folder = home / "settings/mynas/cloud/alice"
    (folder / "config.conf").rename(folder / "config")
    (folder / "excludes.txt").rename(folder / "excludes")
    (home / "settings/mynas/device/mac/excludes.txt").unlink()
    out, _ = compare(home, rust_cli, ["check"], 1)
    assert "invalid cloud/alice" in out and "invalid device/mac" in out
    out, err = compare(home, rust_cli, ["backup", "--all", "--dry-run"], 2)
    assert out.startswith("rclone sync bob_drive:")
    assert err.endswith("failed sources: cloud/alice, device/mac\n")


def test_disabled_log_and_unset_defaults(home, rust_cli):
    path = home / "settings/mynas/mynas.conf"
    path.write_text("NAS_HOME=home\nSOURCES=device/mac\n")
    out, _ = compare(home, rust_cli, ["backup", "--all", "--dry-run"], 0)
    assert "--exclude /" not in out
    assert out.endswith("--create-empty-src-dirs\n")


def test_summary_from_log_only(home, rust_cli):
    (home / "settings/mynas/mynas.conf").unlink()
    empty, _ = compare(home, rust_cli, ["summary"], 0)
    assert empty == "No backup sessions found.\n"
    log = home / "state/mynas/mynas.log"
    log.parent.mkdir(parents=True)
    log.write_bytes(
        b"rclone noise \xff\n"
        + b"""2026-12-27T23:59:55+01:00 backup sync started for device/mac (verbosity=1)
2026-12-28T00:00:02+01:00 backup sync finished (exit=0) for device/mac
2026-12-28T00:00:02+01:00 backup sync started for cloud/old (verbosity=1)
2026-12-28T00:00:05+01:00 backup sync failed for cloud/old: private details
2026-12-28T00:00:05+01:00 backup sync started for device/mac (verbosity=1)
2026-12-28T00:00:08+01:00 backup sync finished (exit=0) for device/mac
2026-12-28T00:00:09+01:00 backup list started for device/mac (verbosity=1)
2026-12-28T00:00:10+01:00 session a begin
2026-12-28T00:00:10+01:00 session a backup sync started for cloud/a (verbosity=1)
2026-12-28T00:00:11+01:00 session b begin
2026-12-28T00:00:11+01:00 session b backup sync started for cloud/b (verbosity=1)
2026-12-28T00:00:12+01:00 session a backup sync finished (exit=0) for cloud/a
2026-12-28T00:00:12+01:00 session a end
"""
    )
    latest, _ = compare(home, rust_cli, ["summary"], 0)
    assert "cloud/b" in latest and "INCOMPLETE" in latest and "cloud/a" not in latest
    dated, _ = compare(home, rust_cli, ["summary", "--date", "20261227"], 0)
    assert "00:00:10" in dated and "estimated grouping" in dated
    assert "1 succeeded, 1 failed" in dated and "private details" not in dated
    listing, _ = compare(home, rust_cli, ["summary", "--list"], 0)
    assert len(listing.splitlines()) == 5
    first = listing.splitlines()[1].split()[0]
    assert compare(home, rust_cli, ["summary", "--session", first], 0)[0] == dated
    all_runs, _ = compare(home, rust_cli, ["summary", "--all"], 0)
    assert all_runs.count("Backup summary") == 4
    one, _ = compare(home, rust_cli, ["summary", "--session", "a"], 0)
    assert "cloud/a" in one and "00:00:02" in one and "cloud/b" not in one
    compare(home, rust_cli, ["summary", "--date", "20260230"], 2)
    compare(home, rust_cli, ["summary", "--session", "missing"], 2)
