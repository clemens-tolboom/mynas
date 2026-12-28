"""Use temporary logs and local subprocesses only."""

import subprocess
import sys
from io import StringIO
from pathlib import Path

import pytest

from mynas import backup, cli, runlog


@pytest.mark.parametrize("platform", ["darwin", "linux"])
def test_log_paths(tmp_path: Path, monkeypatch, platform):
    monkeypatch.setattr(Path, "home", lambda: tmp_path)
    monkeypatch.setattr(sys, "platform", platform)
    monkeypatch.delenv("XDG_STATE_HOME", raising=False)
    assert runlog.log_path() == tmp_path / ".local/state/mynas/mynas.log"
    for invalid in ("", "relative/path"):
        monkeypatch.setenv("XDG_STATE_HOME", invalid)
        assert runlog.log_path() == tmp_path / ".local/state/mynas/mynas.log"
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    assert runlog.log_path() == tmp_path / "state/mynas/mynas.log"


def test_windows_log_path(tmp_path: Path, monkeypatch):
    monkeypatch.setattr(sys, "platform", "win32")
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path / "local"))
    assert runlog.log_path() == tmp_path / "local/mynas/Logs/mynas.log"


@pytest.fixture
def logged_config(tmp_path: Path, monkeypatch) -> Path:
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("USERPROFILE", str(tmp_path))
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path / "AppData/Local"))
    monkeypatch.delenv("XDG_STATE_HOME", raising=False)
    path = tmp_path / "mynas.conf"
    path.write_text("NAS_HOME=home\nSOURCES=device/test\nLOG_ENABLED=true\nLOG_VERBOSITY=1\n")
    folder = tmp_path / "device/test"
    folder.mkdir(parents=True)
    (folder / "config.conf").write_text("OWNER=test\nNAS_REMOTE=nas:\nSOURCE_PATH=~\n")
    (folder / "excludes.txt").touch()
    return path


def test_check_and_dry_run_do_not_create_logs(logged_config: Path, capsys):
    args = ["--config", str(logged_config)]
    assert cli.main([*args, "check"]) == 0
    assert str(runlog.log_path()) in capsys.readouterr().out
    assert cli.main([*args, "backup", "--all", "--dry-run"]) == 0
    command = capsys.readouterr().out.rstrip()
    assert command.endswith(" -v")
    assert f"--exclude /{runlog.log_path().relative_to(Path.home()).as_posix()}" in command
    source = logged_config.parent / "Documents"
    source.mkdir()
    profile = logged_config.parent / "device/test/config.conf"
    profile.write_text(profile.read_text().replace("SOURCE_PATH=~", f"SOURCE_PATH={source}"))
    assert cli.main([*args, "backup", "--all", "--dry-run", "-vv"]) == 0
    command = capsys.readouterr().out.rstrip()
    assert command.endswith(" -vv")
    assert "--exclude " not in command
    assert not runlog.log_path().parent.exists()


def test_logged_sync_and_list(logged_config: Path, monkeypatch, capsys):
    # Replace rclone with a small child process so the real stderr pipe is exercised.
    popen = subprocess.Popen

    def fake_rclone(command, **kwargs):
        assert command[0] == "rclone" and command[-1] == "-v"
        script = "import sys; print('rclone diagnostic', file=sys.stderr)"
        if command[1] == "lsf":
            script += "; print('20261216-090000/')"
        return popen([sys.executable, "-c", script], **kwargs)

    monkeypatch.setattr(subprocess, "Popen", fake_rclone)
    args = ["--config", str(logged_config), "backup"]
    assert cli.main([*args, "--all"]) == 0
    out = capsys.readouterr()
    assert out.out.endswith("1 succeeded, 0 failed\n")
    assert "nas:home" not in out.out
    assert cli.main(["summary"]) == 0
    assert capsys.readouterr().out == out.out
    assert "rclone diagnostic" in out.err
    first = runlog.log_path().read_text()
    assert "backup sync started" in first
    assert "rclone diagnostic" in first
    assert "backup sync finished (exit=0)" in first

    assert cli.main([*args, "list"]) == 0
    assert capsys.readouterr().out == "20261216-090000\n"
    log = runlog.log_path().read_text()
    assert log.startswith(first)
    assert "backup list finished (exit=0)" in log


def test_logged_failure_still_reaches_terminal(logged_config: Path, monkeypatch, capsys):
    text = logged_config.read_text().replace("LOG_VERBOSITY=1", "LOG_VERBOSITY=0")
    logged_config.write_text(text)

    popen = subprocess.Popen

    def failed(command, **kwargs):
        assert command[1] == "sync"
        script = "import sys; print('NAS unavailable', file=sys.stderr); sys.exit(5)"
        return popen([sys.executable, "-c", script], **kwargs)

    monkeypatch.setattr(subprocess, "Popen", failed)
    assert cli.main(["--config", str(logged_config), "backup", "--all"]) == 1
    result = capsys.readouterr()
    assert "NAS unavailable" in result.err
    assert "FAILED" in result.out and "0 succeeded, 1 failed" in result.out
    assert cli.main(["summary"]) == 0
    assert capsys.readouterr().out == result.out
    log = runlog.log_path().read_text()
    assert "NAS unavailable" in log
    assert "backup sync failed" in log
    assert "rclone failed with 5" in log


def test_notice_reaches_terminal_and_log_without_verbose_flags(monkeypatch, capsys):
    popen = subprocess.Popen

    def notice(command, **kwargs):
        script = "import sys; print('NOTICE: warning', file=sys.stderr)"
        return popen([sys.executable, "-c", script], **kwargs)

    monkeypatch.setattr(subprocess, "Popen", notice)
    log = StringIO()
    backup.run(["rclone", "sync", "source", "target"], log=log)
    backup._lsf(["target"], 0, log)
    assert log.getvalue() == capsys.readouterr().err == "NOTICE: warning\n" * 2


def test_verbose_failure_streams_and_preserves_exit_code(capsys):
    log = StringIO()
    script = "import sys; print('connection failed', file=sys.stderr); sys.exit(5)"
    with pytest.raises(subprocess.CalledProcessError) as error:
        backup.run([sys.executable, "-c", script], verbosity=2, log=log)
    assert error.value.returncode == 5
    assert log.getvalue() == capsys.readouterr().err == "connection failed\n"


def test_logged_list_does_not_hide_unrelated_errors(logged_config: Path, monkeypatch, capsys):
    def failed(command, **kwargs):
        return subprocess.CompletedProcess(command, 1, "", "config not found\n")

    monkeypatch.setattr(subprocess, "run", failed)
    assert cli.main(["--config", str(logged_config), "backup", "list"]) == 1
    assert "config not found" in capsys.readouterr().err
    assert "backup list failed" in runlog.log_path().read_text()


def test_missing_history_is_not_a_logged_error(logged_config: Path, monkeypatch, capsys):
    def missing(command, **kwargs):
        return subprocess.CompletedProcess(command, 3, "", "ERROR: directory not found\n")

    monkeypatch.setattr(subprocess, "run", missing)
    assert cli.main(["--config", str(logged_config), "backup", "list", "-vv"]) == 0
    captured = capsys.readouterr()
    assert captured.out == "no versions\n"
    assert not captured.err
    assert "ERROR" not in runlog.log_path().read_text()


def test_disabled_logging_keeps_configured_verbosity(logged_config: Path, monkeypatch):
    text = logged_config.read_text().replace("LOG_ENABLED=true", "LOG_ENABLED=false")
    logged_config.write_text(text)

    def fake_list(command, **kwargs):
        assert command[-1] == "-v"
        return subprocess.CompletedProcess(command, 0, "", "")

    monkeypatch.setattr(subprocess, "run", fake_list)
    assert cli.main(["--config", str(logged_config), "backup", "list"]) == 0
    assert not runlog.log_path().exists()


def test_unwritable_log_stops_before_sync(logged_config: Path, monkeypatch, capsys):
    path = runlog.log_path()
    path.mkdir(parents=True)
    monkeypatch.setattr(backup, "run", lambda *a, **kw: pytest.fail("unexpected sync"))
    assert cli.main(["--config", str(logged_config), "backup", "--all"]) == 2
    assert "cannot write backup log" in capsys.readouterr().err
