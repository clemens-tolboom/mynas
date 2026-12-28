"""Verify the allowlist and isolation between local and cloud backups."""

import os
import shlex
import shutil
import subprocess
from pathlib import Path

import pytest

from mynas import backup, cli, config
from mynas.sources import load_source

ORDER = ("cloud/alice-drive", "device/mac-mini", "cloud/clemens-drive")


@pytest.fixture
def settings(tmp_path: Path) -> Path:
    path = tmp_path / "mynas.conf"
    path.write_text(f"NAS_HOME=home\nSOURCES={','.join(ORDER)}\n")
    for name in (*ORDER, "cloud/disabled"):
        profile = tmp_path / name
        profile.mkdir(parents=True)
        owner = "alice" if "alice" in name else "clemens"
        if name.startswith("device/"):
            folder = tmp_path / "local files"
            folder.mkdir()
            location = f"SOURCE_PATH={folder}"
        else:
            location = f"SOURCE_REMOTE={profile.name}:"
        (profile / "config.conf").write_text(
            f"OWNER={owner}\nNAS_REMOTE=nas-{owner}:\n{location}\n"
        )
        (profile / "excludes.txt").write_text("*.tmp\n")
    return path


def test_preview_routes_each_source(settings, capsys, monkeypatch):
    monkeypatch.setattr(backup, "run", lambda *a, **kw: pytest.fail("unexpected sync"))
    monkeypatch.setattr(backup, "prune", lambda *a, **kw: pytest.fail("unexpected prune"))
    assert cli.main(["--config", str(settings), "backup", "--all", "--dry-run"]) == 0
    commands = [shlex.split(line) for line in capsys.readouterr().out.splitlines()]
    assert len(commands) == 3
    assert [cmd[2] for cmd in commands] == [
        "alice-drive:",
        str(settings.parent / "local files"),
        "clemens-drive:",
    ]
    for cmd, name, owner in zip(commands, ORDER, ("alice", "clemens", "clemens"), strict=True):
        base = f"nas-{owner}:home/backups/{name}"
        assert cmd[3] == f"{base}/current"
        assert cmd[cmd.index("--backup-dir") + 1].startswith(f"{base}/versions/")
        assert cmd[cmd.index("--exclude-from") + 1] == str(settings.parent / name / "excludes.txt")


def test_retry_selected_sources_in_config_order(settings, monkeypatch):
    calls = []
    monkeypatch.setattr(backup, "run", lambda cmd, **kw: calls.append(cmd[2]))
    monkeypatch.setattr(backup, "prune", lambda *args, **kw: [])
    args = ["--config", str(settings), "backup", "--source", ORDER[2]]
    for bad in (ORDER[2], "cloud/disabled"):
        assert cli.main([*args, "--source", bad]) == 2
    assert not calls
    assert cli.main([*args, "--source", ORDER[0]]) == 0
    assert calls == ["alice-drive:", "clemens-drive:"]


def test_source_requires_current_filenames(settings):
    folder = settings.parent / ORDER[0]
    (folder / "config.conf").rename(folder / "config")
    (folder / "excludes.txt").rename(folder / "excludes")
    with pytest.raises(FileNotFoundError, match="config.conf"):
        load_source(config.load(settings), ORDER[0])
    assert set(folder.iterdir()) == {folder / "config", folder / "excludes"}


def test_new_config_never_uses_old_excludes(settings):
    folder = settings.parent / ORDER[0]
    (folder / "excludes.txt").rename(folder / "excludes")
    source = load_source(config.load(settings), ORDER[0])
    with pytest.raises(FileNotFoundError, match="excludes.txt"):
        source.check_inputs()


def test_devices_share_only_the_selected_template(settings, capsys):
    root = settings.parent
    settings.write_text("NAS_HOME=home\nSOURCES=device/linux-a,device/linux-b\n")
    shared = root / "templates/linux/excludes.txt"
    shared.parent.mkdir(parents=True)
    shared.write_text("*.cache\n")
    for machine in ("linux-a", "linux-b"):
        folder = root / "device" / machine
        folder.mkdir()
        (folder / "config.conf").write_text(
            f"OWNER=test\nNAS_REMOTE=nas:\nSOURCE_PATH={root}\nEXCLUDE_TEMPLATE=linux\n"
        )
        (folder / "excludes.txt").write_text(f"/{machine}/**\n")

    args = ["--config", str(settings)]
    assert cli.main([*args, "check"]) == 0
    assert capsys.readouterr().out.splitlines().count("ok      templates/linux/excludes.txt") == 2
    assert cli.main([*args, "backup", "--all", "--dry-run"]) == 0
    commands = capsys.readouterr().out.splitlines()
    for command, machine in zip(commands, ("linux-a", "linux-b"), strict=True):
        parts = shlex.split(command)
        paths = [parts[i + 1] for i, flag in enumerate(parts) if flag == "--exclude-from"]
        assert paths == [str(shared), str(root / "device" / machine / "excludes.txt")]


@pytest.mark.parametrize("value", ["", "../linux", "other"])
def test_invalid_device_template(settings, value):
    path = settings.parent / "device/mac-mini/config.conf"
    path.write_text(path.read_text() + f"EXCLUDE_TEMPLATE={value}\n")
    with pytest.raises(ValueError, match="EXCLUDE_TEMPLATE"):
        load_source(config.load(settings), "device/mac-mini")


def test_missing_shared_rules_stop_the_device(settings, capsys):
    path = settings.parent / "device/mac-mini/config.conf"
    path.write_text(path.read_text() + "EXCLUDE_TEMPLATE=macos\n")
    args = ["--config", str(settings)]
    assert cli.main([*args, "check"]) == 1
    missing = str(settings.parent / "templates/macos/excludes.txt")
    assert missing in capsys.readouterr().out
    assert cli.main([*args, "backup", "--all", "--dry-run"]) == 2
    out = capsys.readouterr()
    assert missing in out.err
    assert "device/mac-mini" not in out.out
    assert out.out.count("rclone sync ") == 2


def test_only_listed_entries_are_eligible(settings, capsys, monkeypatch):
    monkeypatch.setattr(subprocess, "Popen", lambda *a, **kw: pytest.fail("unexpected rclone"))
    args = ["--config", str(settings)]
    assert cli.main([*args, "list"]) == 0
    assert capsys.readouterr().out.splitlines() == [
        "Backups",
        *(f"  {name}" for name in ORDER),
        "  cloud/disabled (inactive)",
    ]
    assert cli.main([*args, "check"]) == 0
    assert capsys.readouterr().out.splitlines()[-2:] == ["", "warn    cloud/disabled (inactive)"]
    for action in ([], ["list"], ["search", "x"]):
        assert cli.main([*args, "backup", *action, "--source", "cloud/disabled"]) == 2
        assert "not listed in SOURCES" in capsys.readouterr().err


def test_list_recognizes_only_complete_inactive_pairs(settings, capsys):
    for name, files in {
        "device/old": ("config", "excludes"),
        "device/empty": (),
        "device/mixed": ("config.conf", "excludes"),
        "cloud/missing": ("config.conf",),
        "cloud/invalid name": ("config.conf", "excludes.txt"),
        "templates/linux": ("config.conf", "excludes.txt"),
    }.items():
        folder = settings.parent / name
        folder.mkdir(parents=True)
        for filename in files:
            (folder / filename).touch()

    assert cli.main(["--config", str(settings), "list"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[1 + len(ORDER) :] == [
        "  cloud/disabled (inactive)",
        "warning device/mixed: missing excludes.txt",
        "warning device/old: missing config.conf, excludes.txt",
        "warning cloud/missing: missing excludes.txt",
    ]


def test_list_warns_on_misnamed_files(settings, capsys):
    for name, files in {
        "cloud/onedrive": ("config.conf", "_excludes.txt"),
        "device/partial": ("config", "_excludes.txt"),
        "cloud/dotfiles": (".DS_Store",),
    }.items():
        folder = settings.parent / name
        folder.mkdir(parents=True)
        for filename in files:
            (folder / filename).touch()

    assert cli.main(["--config", str(settings), "backup"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines == [
        "Backups",
        *(f"  {name}" for name in ORDER),
        "  cloud/disabled (inactive)",
        "warning device/partial: missing config.conf, excludes.txt",
        "warning cloud/onedrive: missing excludes.txt",
    ]


@pytest.mark.parametrize(
    ("key", "value"),
    [
        ("OWNER", ""),
        ("NAS_ACCOUNT", "alice"),
        ("NAS_REMOTE", "nas-alice"),
        ("NAS_REMOTE", "nas-alice:other/path"),
        ("SOURCE_REMOTE", "nas-alice:"),
        ("SOURCE_REMOTE", "/local/path"),
        ("SOURCE_PATH", "/local/path"),
        ("EXCLUDE_TEMPLATE", "linux"),
    ],
)
def test_invalid_profile(settings, key, value):
    path = settings.parent / ORDER[0] / "config.conf"
    values = config.parse(path.read_text())
    values[key] = value
    path.write_text("".join(f"{k}={v}\n" for k, v in values.items()))
    with pytest.raises(ValueError, match=key):
        load_source(config.load(settings), ORDER[0])


def test_sequential_sync_prune_and_combined_failures(settings, monkeypatch, capsys):
    events = []

    def sync(command, **kw):
        events.append(("sync", command[2]))
        if command[2] == "alice-drive:":
            raise subprocess.CalledProcessError(5, command, stderr="cloud offline")

    def prune(source, **kw):
        events.append(("prune", source.name))
        if source.name == "device/mac-mini":
            raise subprocess.CalledProcessError(5, ["rclone", "purge"], stderr="prune failed")
        return []

    monkeypatch.setattr(backup, "run", sync)
    monkeypatch.setattr(backup, "prune", prune)
    assert cli.main(["--config", str(settings), "backup", "--all"]) == 1
    assert events == [
        ("sync", "alice-drive:"),
        ("sync", str(settings.parent / "local files")),
        ("prune", "device/mac-mini"),
        ("sync", "clemens-drive:"),
        ("prune", "cloud/clemens-drive"),
    ]
    out = capsys.readouterr()
    assert "cloud offline" in out.err and "prune failed" in out.err
    assert out.err.strip().endswith("failed sources: cloud/alice-drive, device/mac-mini")
    assert "cloud/clemens-drive" in out.out
    assert out.out.count("FAILED") == 2
    assert out.out.endswith("1 succeeded, 2 failed\n")


def test_check_reports_all_invalid_sources_and_backup_continues(settings, capsys):
    (settings.parent / ORDER[0] / "config.conf").rename(settings.parent / "missing-config")
    (settings.parent / ORDER[1] / "excludes.txt").rename(settings.parent / "missing-excludes")
    args = ["--config", str(settings)]
    assert cli.main([*args, "check"]) == 1
    out = capsys.readouterr().out
    assert "invalid cloud/alice-drive" in out and "invalid device/mac-mini" in out
    assert "ok      cloud/clemens-drive" in out
    assert cli.main([*args, "backup", "--all", "--dry-run"]) == 2
    assert capsys.readouterr().out.startswith("rclone sync clemens-drive:")


def test_list_and_search_scope(settings, monkeypatch, capsys):
    calls = []

    def fake_run(command, **kwargs):
        calls.append(command[-1])
        if "--dirs-only" in command:
            return subprocess.CompletedProcess(command, 0, "20261201-100000/\n", "")
        code = 0 if command[-1].endswith("/current/notes.txt") else 4
        return subprocess.CompletedProcess(command, code, "", "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    args = ["--config", str(settings), "backup"]
    assert cli.main([*args, "list"]) == 0
    assert capsys.readouterr().out.splitlines() == [f"{name} 20261201-100000" for name in ORDER]
    calls.clear()
    assert cli.main([*args, "--source", ORDER[0], "list"]) == 0
    assert calls == ["nas-alice:home/backups/cloud/alice-drive/versions/"]
    capsys.readouterr()
    assert cli.main([*args, "--source", ORDER[2], "list", "--source", ORDER[0]]) == 0
    assert capsys.readouterr().out.splitlines() == [
        f"{name} 20261201-100000" for name in (ORDER[0], ORDER[2])
    ]
    assert cli.main([*args, "search", "notes.txt"]) == 0
    assert capsys.readouterr().out.splitlines() == [f"{name} current" for name in ORDER]
    calls.clear()
    assert cli.main([*args, "search", "notes.txt", "--source", ORDER[0]]) == 0
    assert capsys.readouterr().out == "current\n"
    assert all(call.startswith("nas-alice:home/") for call in calls)
    calls.clear()
    assert cli.main([*args, "search", "../secret"]) == 2
    assert not calls


@pytest.mark.skipif(not shutil.which("rclone"), reason="requires rclone")
@pytest.mark.parametrize(
    ("template", "os_cache"),
    [
        ("macos", "Library/Caches"),
        ("linux", ".local/share/Trash"),
        ("windows", "AppData/Local/Temp"),
    ],
)
def test_local_rclone_round_trip(settings, monkeypatch, capsys, template, os_cache):
    """Use only local aliases and a private rclone configuration in the test directory."""
    tmp = settings.parent
    for key in list(os.environ):
        if key.startswith("RCLONE_"):
            monkeypatch.delenv(key)
    monkeypatch.setenv("HOME", str(tmp))
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp))
    remotes = tmp / "rclone.conf"
    monkeypatch.setenv("RCLONE_CONFIG", str(remotes))
    roots = ("alice-drive", "clemens-drive", "nas-alice", "nas-clemens")
    remotes.write_text(
        "".join(f"[{name}]\ntype = alias\nremote = {tmp / name}\n" for name in roots)
    )
    for name in roots:
        (tmp / name).mkdir()
    shared = Path("templates") / template / "excludes.txt"
    (tmp / shared).parent.mkdir(parents=True)
    shutil.copyfile(Path(__file__).parents[1] / "config" / shared, tmp / shared)
    device = tmp / "device/mac-mini"
    path = device / "config.conf"
    path.write_text(path.read_text() + f"EXCLUDE_TEMPLATE={template}\n")
    (device / "excludes.txt").write_text("skip-device.txt\n")
    for folder in ("alice-drive", "local files", "clemens-drive"):
        (tmp / folder / "test.txt").write_text(folder)
        (tmp / folder / "skip.tmp").write_text("skip")
        (tmp / folder / "skip-device.txt").write_text("device only")
        (tmp / folder / os_cache).mkdir(parents=True)
        (tmp / folder / os_cache / "data.txt").write_text("shared rule")

    args = ["--config", str(settings), "backup"]
    assert cli.main([*args, "--all"]) == 0
    alice = tmp / "nas-alice/home/backups/cloud/alice-drive"
    clemens = tmp / "nas-clemens/home/backups"
    assert (alice / "current/test.txt").read_text() == "alice-drive"
    assert (clemens / "device/mac-mini/current/test.txt").read_text() == "local files"
    assert not (clemens / "device/mac-mini/current" / os_cache / "data.txt").exists()
    assert not (clemens / "device/mac-mini/current/skip-device.txt").exists()
    assert (alice / "current" / os_cache / "data.txt").exists()
    assert (alice / "current/skip-device.txt").exists()
    assert (clemens / "cloud/clemens-drive/current/test.txt").read_text() == "clemens-drive"
    assert not (alice / "current/skip.tmp").exists()
    assert not (tmp / "nas-clemens/home/backups/cloud/alice-drive").exists()
    (tmp / "alice-drive/test.txt").write_text("changed cloud file")
    assert cli.main([*args, "--source", ORDER[0]]) == 0
    assert (alice / "current/test.txt").read_text() == "changed cloud file"
    (previous,) = (alice / "versions").glob("*/test.txt")
    assert previous.read_text() == "alice-drive"
    capsys.readouterr()
    assert cli.main([*args, "search", "test.txt", "--source", ORDER[0]]) == 0
    assert capsys.readouterr().out.splitlines() == ["current", previous.parent.name]
