"""Read Rust history and write one local version in the isolated Rust fixture."""

import os
import subprocess
import sys
import warnings
from pathlib import Path
from zipfile import ZipFile

from mynas import backup, config
from mynas.sources import load_source


def check_duplicate_notices(root: Path, rust_cli: str):
    # ZIP can represent same-name entries even on a case-insensitive host.
    archive = root / "files.zip"
    with ZipFile(archive, "w") as data, warnings.catch_warnings():
        warnings.filterwarnings("ignore", message="Duplicate name:", category=UserWarning)
        for index, name in enumerate(["first", "first", "second", "second", "second"]):
            data.writestr(name, str(index))
    remotes = root / "archive.conf"
    remotes.write_text(
        f"[files]\ntype = archive\nremote = {archive}\n[nas]\ntype = alias\nremote = {root}/copy\n"
    )
    profile = root / "cloud/files"
    profile.mkdir(parents=True)
    (profile / "config.conf").write_text(
        "OWNER=test\nNAS_ACCOUNT=test\nNAS_REMOTE=nas:\nSOURCE_REMOTE=files:\n"
    )
    (profile / "excludes.txt").touch()
    config_path = root / "duplicate.conf"
    notice = "Duplicate object found in source - ignoring"
    summary = "files: Skipped 3 duplicate source files in total"
    python = [
        sys.executable,
        "-I",
        "-B",
        "-c",
        "from mynas.cli import main; raise SystemExit(main())",
    ]
    for cli in ([rust_cli], python):
        for level, enabled in ((0, True), (1, True), (2, True), (1, False)):
            config_path.write_text(
                f"NAS_HOME_PREFIX=homes\nSOURCES=cloud/files\nLOG_ENABLED={str(enabled).lower()}\n"
                f"LOG_VERBOSITY={level}\n"
            )
            state = root / f"state-{Path(cli[0]).name}-{level}-{enabled}"
            result = subprocess.run(
                [*cli, "--config", str(config_path), "backup", "--all"],
                env=dict(os.environ, RCLONE_CONFIG=str(remotes), XDG_STATE_HOME=str(state)),
                capture_output=True,
                text=True,
            )
            assert result.returncode == 0, result
            grouped = enabled and level < 2
            assert result.stderr.count(notice) == (1 if grouped else 3), result
            assert (summary in result.stderr) == grouped, result
            log = state / "mynas/mynas.log"
            if enabled:
                assert log.read_text().count(notice) == 3
            else:
                assert not log.exists()
    print("Rust and Python duplicate file notices passed")


def main():
    root = Path.cwd()
    scratch = Path(__file__).resolve().parents[1] / "scratch/rust"
    remotes = root / "selected.conf"
    if (
        root.parent != scratch.resolve()
        or not root.name.startswith("backup-")
        or os.environ.get("RCLONE_CONFIG") != str(remotes)
        or remotes.read_text()
        != (
            f"[nas]\ntype = alias\nremote = {root}/nas\n\n"
            f"[family]\ntype = alias\nremote = {root}/family\n"
        )
    ):
        raise RuntimeError("requires the private local aliases from the isolated test")

    cfg = config.load(root / "mynas.conf")
    device = load_source(cfg, "device/test")
    (stamp,) = backup.list_versions(device)
    assert backup.search(device, Path("sample.txt")) == ["current", stamp]

    cloud = load_source(cfg, "cloud/second")
    if cloud.origin != "family:" or cloud.destination != "nas:homes/bob/backups/cloud/second":
        raise RuntimeError("unexpected test source or destination")
    (root / "family/keep.tmp").write_text("Python update")
    # Keep this version for the Rust history and retention checks.
    backup.run(backup.sync_command(cloud, "20000101-000000"))
    old = root / "nas/homes/bob/backups/cloud/second/versions/20000101-000000/keep.tmp"
    assert old.read_text() == "public"
    check_duplicate_notices(root, sys.argv[1])


if __name__ == "__main__":
    main()
