"""tests for mynas.backup — rclone is never really run."""

import subprocess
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


def test_destination():
    assert backup.destination(CFG) == "nas:homes/clemens/backups/device-mac-mini"


def test_build_command(tmp_path: Path):
    src = tmp_path / "Documents"
    src.mkdir()
    cmd = backup.build_command(src, CFG)
    assert cmd == [
        "rclone",
        "copy",
        str(src),
        "nas:homes/clemens/backups/device-mac-mini",
        "--create-empty-src-dirs",
    ]


def test_source_must_be_dir(tmp_path: Path):
    with pytest.raises(ValueError, match="not a directory"):
        backup.build_command(tmp_path / "nope", CFG)


def test_backup_calls_subprocess(tmp_path: Path, monkeypatch):
    src = tmp_path / "Documents"
    src.mkdir()
    seen = {}

    def fake_run(command, **kwargs):
        seen["command"] = command
        seen["kwargs"] = kwargs
        return subprocess.CompletedProcess(command, 0, "", "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    backup.backup(src, CFG)
    assert seen["command"][:2] == ["rclone", "copy"]
    assert seen["kwargs"] == {"capture_output": True, "text": True, "check": True}


def test_failure_surfaces(tmp_path: Path, monkeypatch):
    src = tmp_path / "Documents"
    src.mkdir()

    def fake_run(command, **kwargs):
        raise subprocess.CalledProcessError(1, command, stderr="boom")

    monkeypatch.setattr(subprocess, "run", fake_run)
    with pytest.raises(subprocess.CalledProcessError):
        backup.backup(src, CFG)
