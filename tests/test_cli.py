"""tests for mynas.cli — rclone is never really run."""

import subprocess
from pathlib import Path

from mynas import backup, cli, config

REQUIRED_CONF = """
DEVICE_OWNER=clemens
DEVICE_MACHINE=mac-mini
NAS_ACCOUNT=clemens
NAS_HOME_PREFIX=homes
"""

PRUNE_CONF = REQUIRED_CONF + "NAS_PRUNE_COUNT=1000\nNAS_PRUNE_AGE=3yr\n"
CONF = PRUNE_CONF + "LOG_ENABLED=false\nLOG_VERBOSITY=0\n"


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
    backup.default_exclude_file = lambda config_path: excludes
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
    monkeypatch.setattr(backup, "default_exclude_file", lambda config_path: excludes)
    monkeypatch.setattr(backup, "run", lambda command, **kw: calls.append(command))
    monkeypatch.setattr(backup, "prune", lambda cfg, **kw: ["20260101-000000"])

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
    excludes = tmp_path / "e"
    excludes.write_text("")
    monkeypatch.setattr(backup, "default_exclude_file", lambda config_path: excludes)
    monkeypatch.setattr(
        backup,
        "run",
        lambda command, **kw: (_ for _ in ()).throw(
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


def test_verbose_adds_rclone_flags(tmp_path: Path, capsys):
    src = tmp_path / "home"
    src.mkdir()
    excludes = tmp_path / "exclude.txt"
    excludes.write_text("*.tmp\n")
    orig = backup.default_exclude_file
    backup.default_exclude_file = lambda config_path: excludes
    try:
        code = cli.main(
            [
                "-vv",
                "--config",
                str(write_conf(tmp_path)),
                "backup",
                "--source",
                str(src),
                "--dry-run",
            ]
        )
    finally:
        backup.default_exclude_file = orig
    assert code == 0
    assert capsys.readouterr().out.rstrip().endswith("-vv")


def test_check_ok(tmp_path: Path, capsys):
    conf = write_conf(tmp_path)
    excludes = backup.default_exclude_file(conf)
    excludes.write_text("*.tmp\n")
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 0
    assert f"ok      {conf}" in out
    assert f"ok      {excludes}" in out
    assert "warning" not in out


def test_check_warns_about_missing_and_blank_settings(tmp_path: Path, capsys, monkeypatch):
    conf = tmp_path / "mynas.conf"
    text = REQUIRED_CONF + "NAS_PRUNE_AGE=  \n"
    conf.write_text(text)
    backup.default_exclude_file(conf).touch()
    monkeypatch.chdir(tmp_path)

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert (
        "warning missing optional settings: NAS_PRUNE_COUNT, NAS_PRUNE_AGE, "
        "LOG_ENABLED, LOG_VERBOSITY" in out.splitlines()
    )
    assert conf.read_text() == text


def test_check_lists_only_missing_logging_settings(tmp_path: Path, capsys):
    conf = tmp_path / "mynas.conf"
    conf.write_text(PRUNE_CONF)
    backup.default_exclude_file(conf).touch()

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert "warning missing optional settings: LOG_ENABLED, LOG_VERBOSITY" in out.splitlines()


def test_check_uses_template_keys_only(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path)
    backup.default_exclude_file(conf).touch()
    template = tmp_path / "dist.mynas.conf"
    template.write_text("# IGNORED=yes\nNAS_PRUNE_COUNT=5\nNEW_SETTING=example\n")
    monkeypatch.setattr(config, "TEMPLATE_PATH", template)

    assert cli.main(["--config", str(conf), "check"]) == 0
    out = capsys.readouterr().out
    assert "warning missing optional settings: NEW_SETTING" in out.splitlines()
    assert "example" not in out


def test_check_missing_template(tmp_path: Path, capsys, monkeypatch):
    conf = write_conf(tmp_path)
    excludes = backup.default_exclude_file(conf)
    excludes.touch()
    template = tmp_path / "missing.conf"
    monkeypatch.setattr(config, "TEMPLATE_PATH", template)

    assert cli.main(["--config", str(conf), "check"]) == 1
    out = capsys.readouterr().out
    assert str(template) in out
    assert f"ok      {excludes}" in out


def test_check_missing(tmp_path: Path, capsys):
    conf = tmp_path / "mynas.conf"
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 1
    assert f"missing {conf}" in out
    assert "missing " in out and "backup-exclude-" in out


def test_check_invalid_config(tmp_path: Path, capsys):
    conf = tmp_path / "mynas.conf"
    conf.write_text("DEVICE_OWNER=clemens\n")
    code = cli.main(["--config", str(conf), "check"])
    out = capsys.readouterr().out
    assert code == 1
    assert f"invalid {conf}: missing keys" in out
    assert "warning missing optional settings: NAS_PRUNE_COUNT, NAS_PRUNE_AGE" in out
