"""tests for mynas.backup — rclone is never really run."""

import subprocess
from datetime import datetime
from pathlib import Path

import pytest

from mynas import backup
from mynas.config import Config

CFG = Config(
    device_owner="clemens",
    device_machine="mac-mini",
    nas_account="clemens",
    nas_home_prefix="homes",
)
ROOT = "nas:homes/clemens/backups/device-mac-mini"


def fake_result(command, code=0, out="", err=""):
    return subprocess.CompletedProcess(command, code, out, err)


def test_stamp():
    assert backup.stamp(datetime(2026, 12, 16, 10, 30, 5)) == "20261216-103005"


def test_sync_command(tmp_path: Path):
    src = tmp_path / "home"
    src.mkdir()
    excludes = tmp_path / "exclude.txt"
    excludes.write_text("*.tmp\n")
    cmd = backup.sync_command(src, CFG, "20261216-103005", excludes)
    assert cmd == [
        "rclone",
        "sync",
        str(src),
        f"{ROOT}/current",
        "--backup-dir",
        f"{ROOT}/versions/20261216-103005",
        "--exclude-from",
        str(excludes),
        "--create-empty-src-dirs",
    ]


def test_sync_command_needs_dir(tmp_path: Path):
    with pytest.raises(ValueError, match="not a directory"):
        backup.sync_command(tmp_path / "nope", CFG, "x", tmp_path / "e")


def test_list_versions(monkeypatch):
    seen = {}

    def fake_run(command, **kwargs):
        seen["command"] = command
        return fake_result(command, out="20261216-090000/\n20261201-100000/\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    assert backup.list_versions(CFG) == ["20261201-100000", "20261216-090000"]
    assert seen["command"] == ["rclone", "lsf", "--dirs-only", f"{ROOT}/versions/"]


def test_list_versions_missing_dir(monkeypatch):
    monkeypatch.setattr(
        subprocess,
        "run",
        lambda command, **kw: fake_result(command, 1, err="directory not found"),
    )
    assert backup.list_versions(CFG) == []


def test_search_hits_current_and_versions(monkeypatch):
    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            return fake_result(command, out="20261201-100000/\n20261216-090000/\n")
        return fake_result(command, out="x\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    target = Path.home() / "Documents" / "notes.txt"
    assert backup.search(CFG, target) == ["current", "20261201-100000", "20261216-090000"]


def test_search_outside_home():
    with pytest.raises(ValueError, match="not inside home"):
        backup.search(CFG, Path("/etc/hosts"))


def test_prune_by_count(monkeypatch):
    purged = []

    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            out = "20261201-100000/\n20261210-100000/\n20261216-100000/\n"
            return fake_result(command, out=out)
        if command[1] == "purge":
            purged.append(command[-1])
            return fake_result(command)
        return fake_result(command, out="data\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    cfg = Config(
        device_owner="c",
        device_machine="m",
        nas_account="c",
        nas_home_prefix="homes",
        nas_prune_count=2,
    )
    root = "nas:homes/c/backups/device-m"
    assert backup.prune(cfg) == ["20261201-100000"]
    assert purged == [f"{root}/versions/20261201-100000"]


def test_prune_by_age(monkeypatch):
    purged = []

    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            return fake_result(command, out="20261201-100000/\n20261210-100000/\n")
        if command[1] == "purge":
            purged.append(command[-1])
            return fake_result(command)
        return fake_result(command, out="data\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    cfg = Config(
        device_owner="c",
        device_machine="m",
        nas_account="c",
        nas_home_prefix="homes",
        nas_prune_age_days=10,
    )
    root = "nas:homes/c/backups/device-m"
    removed = backup.prune(cfg, now=datetime(2026, 12, 16))
    assert removed == ["20261201-100000"]
    assert purged == [f"{root}/versions/20261201-100000"]


def test_prune_removes_empty_version(monkeypatch):
    purged = []

    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            return fake_result(command, out="20261216-100000/\n")
        if command[1] == "purge":
            purged.append(command[-1])
            return fake_result(command)
        return fake_result(command, out="")

    monkeypatch.setattr(subprocess, "run", fake_run)
    assert backup.prune(CFG) == ["20261216-100000"]
    assert purged == [f"{ROOT}/versions/20261216-100000"]


def test_run_raises_with_stderr(monkeypatch):
    monkeypatch.setattr(
        subprocess, "run", lambda command, **kw: fake_result(command, 1, err="boom")
    )
    with pytest.raises(subprocess.CalledProcessError) as info:
        backup.run(["rclone", "lsf", "nas:"])
    assert "boom" in info.value.stderr


def test_verbosity_flags(tmp_path: Path):
    src = tmp_path / "home"
    src.mkdir()
    excludes = tmp_path / "exclude.txt"
    excludes.write_text("*.tmp\n")
    assert "-v" not in backup.sync_command(src, CFG, "s", excludes)
    assert backup.sync_command(src, CFG, "s", excludes, verbosity=1)[-1] == "-v"
    assert backup.sync_command(src, CFG, "s", excludes, verbosity=2)[-1] == "-vv"


def test_list_versions_passes_verbosity(monkeypatch):
    seen = {}

    def fake_run(command, **kwargs):
        seen["command"] = command
        seen["kwargs"] = kwargs
        return fake_result(command, out="20261216-090000/\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    backup.list_versions(CFG, verbosity=1)
    assert "-v" in seen["command"]
    assert seen["kwargs"]["stderr"] is None


def test_run_streams_when_verbose(monkeypatch):
    seen = {}

    def fake_run(command, **kwargs):
        seen.update(kwargs)
        return fake_result(command)

    monkeypatch.setattr(subprocess, "run", fake_run)
    backup.run(["rclone", "lsf", "nas:", "-v"], verbosity=1)
    assert "capture_output" not in seen
    assert "stdout" not in seen


def test_list_versions_missing_dir_exit3(monkeypatch):
    monkeypatch.setattr(
        subprocess,
        "run",
        lambda command, **kw: fake_result(command, 3, err=""),
    )
    assert backup.list_versions(CFG, verbosity=1) == []


def test_default_exclude_file_next_to_config(tmp_path: Path):
    conf = tmp_path / "mynas.conf"
    expected = tmp_path / f"backup-exclude-{backup.exclude_name()}.txt"
    assert backup.default_exclude_file(conf) == expected
