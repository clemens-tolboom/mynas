"""tests for mynas.cli — rclone is never really run."""

import subprocess
from pathlib import Path

from mynas import backup, cli

CONF = """
DEVICE_OWNER=clemens
DEVICE_MACHINE=mac-mini
NAS_ACCOUNT=clemens
NAS_HOME_PREFIX=homes
"""


def write_conf(tmp_path: Path) -> Path:
    path = tmp_path / "mynas.conf"
    path.write_text(CONF)
    return path


def test_dry_run_prints_command(tmp_path: Path, capsys, monkeypatch):
    src = tmp_path / "Documents"
    src.mkdir()
    monkeypatch.setattr(backup, "backup", lambda *a: pytest_fail())

    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", str(src), "--dry-run"])
    out = capsys.readouterr().out

    assert code == 0
    assert out.startswith("rclone copy ")
    assert "nas:homes/clemens/backups/device-mac-mini" in out


def test_missing_config(tmp_path: Path, capsys):
    code = cli.main(["--config", str(tmp_path / "nope.conf"), "backup", str(tmp_path)])
    assert code == 2
    assert "config not found" in capsys.readouterr().err


def test_backup_ok(tmp_path: Path, capsys, monkeypatch):
    src = tmp_path / "Documents"
    src.mkdir()
    calls = []
    monkeypatch.setattr(backup, "backup", lambda source, cfg: calls.append(source))

    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", str(src)])

    assert code == 0
    assert calls == [src]
    assert "ok:" in capsys.readouterr().out


def test_backup_failure_reports_stderr(tmp_path: Path, capsys, monkeypatch):
    src = tmp_path / "Documents"
    src.mkdir()

    def boom(source, cfg):
        raise subprocess.CalledProcessError(1, "rclone", stderr="nas unreachable")

    monkeypatch.setattr(backup, "backup", boom)
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", str(src)])

    assert code == 1
    assert "nas unreachable" in capsys.readouterr().err


def test_bad_source(tmp_path: Path, capsys):
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", str(tmp_path / "nope")])
    assert code == 2
    assert "not a directory" in capsys.readouterr().err


def pytest_fail():
    raise AssertionError("backup must not run in dry-run mode")
