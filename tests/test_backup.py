"""tests for mynas.backup — rclone is never really run."""

import subprocess
from dataclasses import replace
from datetime import datetime
from pathlib import Path

import pytest

from mynas import backup
from mynas.config import Config
from mynas.sources import Source

SETTINGS = Config(directory=Path("."), sources=("device/mac-mini",), nas_home_prefix="homes")
SOURCE = Source(
    SETTINGS,
    "device/mac-mini",
    "clemens",
    "clemens",
    "nas-clemens:",
    Path.home(),
    Path("device/mac-mini/excludes.txt"),
)
ROOT = "nas-clemens:homes/clemens/backups/device/mac-mini"


@pytest.fixture
def local(tmp_path: Path) -> Source:
    src = tmp_path / "home"
    src.mkdir()
    source = replace(
        SOURCE,
        config=replace(SETTINGS, directory=tmp_path),
        origin=src,
        excludes=tmp_path / SOURCE.excludes,
    )
    source.excludes.parent.mkdir(parents=True)
    source.excludes.write_text("*.tmp\n")
    return source


def fake_result(command, code=0, out="", err=""):
    return subprocess.CompletedProcess(command, code, out, err)


def test_stamp():
    assert backup.stamp(datetime(2026, 12, 16, 10, 30, 5)) == "20261216-103005"


def test_sync_command(local):
    cmd = backup.sync_command(local, "20261216-103005")
    assert cmd == [
        "rclone",
        "sync",
        str(local.origin),
        f"{ROOT}/current",
        "--backup-dir",
        f"{ROOT}/versions/20261216-103005",
        "--exclude-from",
        str(local.excludes),
        "--create-empty-src-dirs",
    ]


def test_sync_command_needs_dir(tmp_path: Path):
    with pytest.raises(ValueError, match="not a directory"):
        backup.sync_command(replace(SOURCE, origin=tmp_path / "nope"), "x")


def test_list_versions(monkeypatch):
    seen = {}

    def fake_run(command, **kwargs):
        seen["command"] = command
        return fake_result(command, out="20261216-090000/\n20261201-100000/\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    assert backup.list_versions(SOURCE) == ["20261201-100000", "20261216-090000"]
    assert seen["command"] == ["rclone", "lsf", "--dirs-only", f"{ROOT}/versions/"]


def test_list_versions_missing_dir(monkeypatch):
    monkeypatch.setattr(
        subprocess,
        "run",
        lambda command, **kw: fake_result(command, 1, err="directory not found"),
    )
    assert backup.list_versions(SOURCE) == []


def test_search_hits_current_and_versions(monkeypatch):
    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            return fake_result(command, out="20261201-100000/\n20261216-090000/\n")
        return fake_result(command, out="x\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    target = Path.home() / "Documents" / "notes.txt"
    assert backup.search(SOURCE, target) == ["current", "20261201-100000", "20261216-090000"]


def test_search_outside_home():
    with pytest.raises(ValueError, match="not inside"):
        backup.search(SOURCE, Path("/etc/hosts"))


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
    source = replace(SOURCE, config=replace(SETTINGS, nas_prune_count=2))
    assert backup.prune(source) == ["20261201-100000"]
    assert purged == [f"{ROOT}/versions/20261201-100000"]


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
    source = replace(SOURCE, config=replace(SETTINGS, nas_prune_age_days=10))
    removed = backup.prune(source, now=datetime(2026, 12, 16))
    assert removed == ["20261201-100000"]
    assert purged == [f"{ROOT}/versions/20261201-100000"]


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
    assert backup.prune(SOURCE) == ["20261216-100000"]
    assert purged == [f"{ROOT}/versions/20261216-100000"]


def test_run_raises_with_stderr(monkeypatch):
    monkeypatch.setattr(
        subprocess, "run", lambda command, **kw: fake_result(command, 1, err="boom")
    )
    with pytest.raises(subprocess.CalledProcessError) as info:
        backup.run(["rclone", "lsf", "nas:"])
    assert "boom" in info.value.stderr


def test_verbosity_flags(local):
    assert "-v" not in backup.sync_command(local, "s")
    assert backup.sync_command(local, "s", verbosity=1)[-1] == "-v"
    assert backup.sync_command(local, "s", verbosity=2)[-1] == "-vv"


def test_list_versions_passes_verbosity(monkeypatch, capsys):
    seen = {}

    def fake_run(command, **kwargs):
        seen["command"] = command
        return fake_result(command, out="20261216-090000/\n", err="listing diagnostics\n")

    monkeypatch.setattr(subprocess, "run", fake_run)
    backup.list_versions(SOURCE, verbosity=1)
    assert "-v" in seen["command"]
    assert capsys.readouterr().err == "listing diagnostics\n"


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
    assert backup.list_versions(SOURCE, verbosity=1) == []


def test_source_excludes(local):
    assert local.excludes == local.config.directory / "device/mac-mini/excludes.txt"


def test_failed_empty_folder_check_cannot_trigger_purge(monkeypatch):
    def fake_run(command, **kwargs):
        if "--dirs-only" in command:
            return fake_result(command, out="20261201-100000/\n")
        assert command[1] == "lsf"
        return fake_result(command, code=5, err="network error")

    monkeypatch.setattr(subprocess, "run", fake_run)
    with pytest.raises(subprocess.CalledProcessError):
        backup.prune(SOURCE)
