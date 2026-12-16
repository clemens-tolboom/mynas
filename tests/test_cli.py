"""tests for mynas.cli — rclone is never really run."""

import subprocess
from pathlib import Path

from mynas import backup, cli

CONF = """
DEVICE_OWNER=clemens
DEVICE_MACHINE=mac-mini
NAS_ACCOUNT=clemens
NAS_HOME_PREFIX=homes
NAS_PRUNE_COUNT=1000
NAS_PRUNE_AGE=3yr
"""


def write_conf(tmp_path: Path) -> Path:
    path = tmp_path / "mynas.conf"
    path.write_text(CONF)
    return path


def test_dry_run_prints_command(tmp_path: Path, capsys):
    src = tmp_path / "home"
    src.mkdir()
    excludes = tmp_path / "exclude.txt"
    excludes.write_text("*.tmp\n")

    orig = backup.default_exclude_file
    backup.default_exclude_file = lambda: excludes
    try:
        code = cli.main(
            ["--config", str(write_conf(tmp_path)), "backup", "--source", str(src), "--dry-run"]
        )
    finally:
        backup.default_exclude_file = orig
    out = capsys.readouterr().out

    assert code == 0
    assert out.startswith("rclone sync ")
    assert "nas:homes/clemens/backups/device-mac-mini/current" in out
    assert "--backup-dir" in out
    assert "/versions/" in out
    assert str(excludes) in out


def test_missing_config(tmp_path: Path, capsys):
    code = cli.main(["--config", str(tmp_path / "nope.conf"), "backup"])
    assert code == 2
    assert "config not found" in capsys.readouterr().err


def test_backup_ok(tmp_path: Path, capsys, monkeypatch):
    src = tmp_path / "home"
    src.mkdir()
    excludes = tmp_path / "exclude.txt"
    excludes.write_text("*.tmp\n")
    calls = []
    monkeypatch.setattr(backup, "default_exclude_file", lambda: excludes)
    monkeypatch.setattr(backup, "run", lambda command: calls.append(command))
    monkeypatch.setattr(backup, "prune", lambda cfg: ["20260101-000000"])

    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "--source", str(src)])
    out = capsys.readouterr().out

    assert code == 0
    assert len(calls) == 1
    assert calls[0][:2] == ["rclone", "sync"]
    assert "ok:" in out
    assert "pruned: 20260101-000000" in out


def test_backup_failure_reports_stderr(tmp_path: Path, capsys, monkeypatch):
    src = tmp_path / "home"
    src.mkdir()
    monkeypatch.setattr(backup, "default_exclude_file", lambda: tmp_path / "e")
    monkeypatch.setattr(
        backup,
        "run",
        lambda command: (_ for _ in ()).throw(
            subprocess.CalledProcessError(1, command, stderr="nas unreachable")
        ),
    )

    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "--source", str(src)])

    assert code == 1
    assert "nas unreachable" in capsys.readouterr().err


def test_bad_source(tmp_path: Path, capsys):
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "--source", "/nope"])
    assert code == 2
    assert "not a directory" in capsys.readouterr().err


def test_backup_list(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(
        backup, "list_versions", lambda cfg: ["20261201-100000", "20261216-090000"]
    )
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "list"])
    assert code == 0
    assert capsys.readouterr().out.splitlines() == ["20261201-100000", "20261216-090000"]


def test_backup_list_empty(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "list_versions", lambda cfg: [])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "list"])
    assert code == 0
    assert capsys.readouterr().out.strip() == "no versions"


def test_backup_search(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "search", lambda cfg, path: ["current", "20261201-100000"])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "search", "Documents/a"])
    assert code == 0
    assert capsys.readouterr().out.splitlines() == ["current", "20261201-100000"]


def test_backup_search_missing(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "search", lambda cfg, path: [])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "search", "nope"])
    assert code == 1
    assert "not found" in capsys.readouterr().out
