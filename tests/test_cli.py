"""tests for mynas.cli — rclone is never really run."""

import subprocess
from pathlib import Path

import pytest

from mynas import __version__, backup, cli, config

REQUIRED_CONF = """
SOURCES=device/mac-mini
NAS_HOME=home
"""

PRUNE_CONF = REQUIRED_CONF + "NAS_PRUNE_COUNT=1000\nNAS_PRUNE_AGE=3yr\n"
CONF = PRUNE_CONF + "LOG_ENABLED=false\nLOG_VERBOSITY=0\n"


def write_conf(tmp_path: Path, text: str = CONF) -> Path:
    path = tmp_path / "mynas.conf"
    path.write_text(text)
    folder = tmp_path / "device/mac-mini"
    folder.mkdir(parents=True)
    (folder / "config.conf").write_text(
        f"OWNER=clemens\nNAS_REMOTE=nas-clemens:\nSOURCE_PATH={tmp_path}\n"
    )
    (folder / "excludes.txt").write_text("*.tmp\n")
    return path


def test_version_without_command_or_config(tmp_path: Path, capsys):
    with pytest.raises(SystemExit) as exit_info:
        cli.main(["--config", str(tmp_path / "missing.conf"), "--version"])
    assert exit_info.value.code == 0
    result = capsys.readouterr()
    assert result.out == f"mynas {__version__}\n"
    assert result.err == ""


def test_reject_short_version_flag(capsys):
    with pytest.raises(SystemExit) as exit_info:
        cli.main(["-V", "list"])
    assert exit_info.value.code == 2
    assert "-V" in capsys.readouterr().err


def test_list_keeps_run_order_and_marks_inactive(tmp_path: Path, capsys, monkeypatch):
    # Neither enabled source has files yet. The Mac mini has both files but is inactive.
    conf = write_conf(
        tmp_path, "NAS_HOME=home\nSOURCES=device/laptop, cloud/work\nLOG_ENABLED=true\n"
    )
    monkeypatch.setattr(cli, "open_log", lambda: pytest.fail("unexpected log"))
    monkeypatch.setattr(subprocess, "Popen", lambda *a, **kw: pytest.fail("unexpected process"))

    assert cli.main(["--config", str(conf), "list"]) == 0
    result = capsys.readouterr()
    assert result.out.splitlines() == [
        "Backups",
        "  device/laptop",
        "  cloud/work",
        "  device/mac-mini (inactive)",
    ]
    assert result.err == ""


def test_list_rejects_bad_config(tmp_path: Path, capsys):
    conf = write_conf(tmp_path, "NAS_HOME=home\nSOURCES=device/laptop,device/laptop\n")
    assert cli.main(["--config", str(conf), "list"]) == 2
    result = capsys.readouterr()
    assert result.out == ""
    assert "duplicate entry in SOURCES" in result.err


def test_backup_without_flags_lists_ids(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path, "NAS_HOME=home\nSOURCES=device/mac-mini\nLOG_ENABLED=true\n")
    laptop = tmp_path / "device/laptop"
    laptop.mkdir()
    (laptop / "config.conf").write_text("OWNER=alex\n")
    (laptop / "excludes.txt").touch()
    monkeypatch.setattr(cli, "open_log", lambda: pytest.fail("unexpected log"))
    monkeypatch.setattr(backup, "run", lambda *a, **kw: pytest.fail("unexpected sync"))

    assert cli.main(["--config", str(conf), "backup"]) == 0
    result = capsys.readouterr()
    assert result.out.splitlines() == [
        "Backups",
        "  device/mac-mini",
        "  device/laptop (inactive)",
    ]
    assert result.err == ""


def test_backup_all_runs_every_source(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path, "NAS_HOME=home\nSOURCES=device/mac-mini, device/laptop\n")
    laptop = tmp_path / "device/laptop"
    laptop.mkdir(parents=True)
    (laptop / "config.conf").write_text(
        f"OWNER=alex\nNAS_REMOTE=nas-alex:\nSOURCE_PATH={tmp_path}\n"
    )
    (laptop / "excludes.txt").write_text("*.tmp\n")
    calls = []
    monkeypatch.setattr(backup, "run", lambda command, **kw: calls.append(command))
    monkeypatch.setattr(backup, "prune", lambda source, **kw: [])

    assert cli.main(["--config", str(conf), "backup", "--all"]) == 0
    assert len(calls) == 2
    assert "nas-clemens:home/backups/device/mac-mini/current" in calls[0]
    assert "nas-alex:home/backups/device/laptop/current" in calls[1]


def test_backup_all_conflicts_with_source(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "run", lambda *a, **kw: pytest.fail("unexpected sync"))
    code = cli.main(
        ["--config", str(write_conf(tmp_path)), "backup", "--all", "--source", "device/mac-mini"]
    )
    assert code == 2
    assert "--all and --source cannot be combined" in capsys.readouterr().err


def test_dry_run_requires_selection_before_loading_config(tmp_path: Path, capsys):
    code = cli.main(["--config", str(tmp_path / "missing"), "backup", "--dry-run"])
    result = capsys.readouterr()
    assert code == 2
    assert result.out == ""
    assert "--all or --source <ID>" in result.err
    assert "mynas list" in result.err


def test_dry_run_prints_command(tmp_path: Path, capsys):
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "--all", "--dry-run"])
    out = capsys.readouterr().out

    assert code == 0
    assert out.startswith("rclone sync ")
    assert "nas-clemens:home/backups/device/mac-mini/current" in out
    assert "--backup-dir" in out
    assert "/versions/" in out
    assert str(tmp_path / "device/mac-mini/excludes.txt") in out


def test_missing_config(tmp_path: Path, capsys):
    code = cli.main(["--config", str(tmp_path / "nope.conf"), "backup"])
    assert code == 2
    assert "config not found" in capsys.readouterr().err


def test_backup_ok(tmp_path: Path, capsys, monkeypatch):
    calls = []
    monkeypatch.setattr(backup, "run", lambda command, **kw: calls.append(command))
    monkeypatch.setattr(backup, "prune", lambda cfg, **kw: ["20260101-000000"])

    code = cli.main(
        ["--config", str(write_conf(tmp_path)), "backup", "--source", "device/mac-mini"]
    )
    out = capsys.readouterr().out

    assert code == 0
    assert len(calls) == 1
    assert calls[0][:2] == ["rclone", "sync"]
    assert "Backup summary" in out and "device/mac-mini" in out
    assert out.endswith("1 succeeded, 0 failed\n")
    assert "nas-clemens:" not in out
    assert "pruned: device/mac-mini 20260101-000000" in out


def test_backup_failure_reports_stderr(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(
        backup,
        "run",
        lambda command, **kw: (_ for _ in ()).throw(
            subprocess.CalledProcessError(1, command, stderr="nas unreachable")
        ),
    )

    code = cli.main(
        ["--config", str(write_conf(tmp_path)), "backup", "--source", "device/mac-mini"]
    )

    assert code == 1
    assert "nas unreachable" in capsys.readouterr().err


def test_bad_source(tmp_path: Path, capsys):
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "--source", "/nope"])
    assert code == 2
    assert "not listed in SOURCES" in capsys.readouterr().err


def test_backup_list(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(
        backup, "list_versions", lambda cfg, **kw: ["20261201-100000", "20261216-090000"]
    )
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "list"])
    assert code == 0
    assert capsys.readouterr().out.splitlines() == ["20261201-100000", "20261216-090000"]


def test_backup_list_empty(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "list_versions", lambda cfg, **kw: [])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "list"])
    assert code == 0
    assert capsys.readouterr().out.strip() == "no versions"


def test_backup_search(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "search", lambda cfg, path, **kw: ["current", "20261201-100000"])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "search", "Documents/a"])
    assert code == 0
    assert capsys.readouterr().out.splitlines() == ["current", "20261201-100000"]


def test_backup_search_missing(tmp_path: Path, capsys, monkeypatch):
    monkeypatch.setattr(backup, "search", lambda cfg, path, **kw: [])
    code = cli.main(["--config", str(write_conf(tmp_path)), "backup", "search", "nope"])
    assert code == 1
    assert "not found" in capsys.readouterr().out


def test_verbose_both_positions(tmp_path: Path, monkeypatch):
    seen = {}

    def fake_list(cfg, **kw):
        seen.update(kw)
        return []

    monkeypatch.setattr(backup, "list_versions", fake_list)
    conf = str(write_conf(tmp_path))

    cli.main(["-v", "--config", conf, "backup", "list"])
    assert seen["verbosity"] == 1
    cli.main(["-v", "--config", conf, "backup", "list", "-v"])
    assert seen["verbosity"] == 2
    cli.main(["--config", conf, "backup", "-vv", "list"])
    assert seen["verbosity"] == 2
    cli.main(["--config", conf, "backup", "list", "-vvvv"])
    assert seen["verbosity"] == 2


def test_verbose_adds_rclone_flags(tmp_path: Path, capsys):
    code = cli.main(["-vv", "--config", str(write_conf(tmp_path)), "backup", "--all", "--dry-run"])
    assert code == 0
    assert capsys.readouterr().out.rstrip().endswith("-vv")


def test_check_ok(tmp_path: Path, capsys):
    conf = write_conf(tmp_path)
    excludes = tmp_path / "device/mac-mini/excludes.txt"
    excludes.write_text("*.tmp\n")
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 0
    assert f"ok      {conf}" in out
    assert "ok      .../excludes.txt" in out.splitlines()
    assert "(inactive)" not in out
    assert "warning" not in out


def test_check_warns_about_missing_and_blank_settings(tmp_path: Path, capsys, monkeypatch):
    text = REQUIRED_CONF + "NAS_PRUNE_AGE=  \n"
    conf = write_conf(tmp_path, text)
    monkeypatch.chdir(tmp_path)

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert (
        "warning missing optional settings: NAS_PRUNE_COUNT, NAS_PRUNE_AGE, "
        "LOG_ENABLED, LOG_VERBOSITY" in out.splitlines()
    )
    assert conf.read_text() == text


def test_check_lists_only_missing_logging_settings(tmp_path: Path, capsys):
    conf = write_conf(tmp_path, PRUNE_CONF)

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert "warning missing optional settings: LOG_ENABLED, LOG_VERBOSITY" in out.splitlines()


def test_check_uses_template_keys_only(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path)
    template = tmp_path / "dist.mynas.conf"
    template.write_text("# IGNORED=yes\nNAS_PRUNE_COUNT=5\nNEW_SETTING=example\n")
    monkeypatch.setattr(config, "TEMPLATE_PATH", template)

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert "warning missing optional settings: NEW_SETTING" in out.splitlines()
    assert "example" not in out


def test_check_missing_template(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path)
    excludes = tmp_path / "device/mac-mini/excludes.txt"
    excludes.touch()
    template = tmp_path / "missing.conf"
    monkeypatch.setattr(config, "TEMPLATE_PATH", template)

    assert cli.main(["--config", str(conf), "check"]) == 1
    out = capsys.readouterr().out
    assert str(template) in out
    assert "ok      .../excludes.txt" in out.splitlines()


def test_check_missing(tmp_path: Path, capsys):
    conf = tmp_path / "mynas.conf"
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 1
    assert f"missing {conf}" in out


def test_check_invalid_config(tmp_path: Path, capsys):
    conf = tmp_path / "mynas.conf"
    conf.write_text("NAS_HOME=home\n")
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 1
    assert f"invalid {conf}: missing keys" in out
    assert "warning missing optional settings: NAS_PRUNE_COUNT, NAS_PRUNE_AGE" in out
