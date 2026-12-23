"""Read Rust history and write one local version in the isolated Rust fixture."""

import os
from pathlib import Path

from mynas import backup, config
from mynas.sources import load_source


def main():
    root = Path.cwd()
    scratch = Path(__file__).resolve().parents[1] / "scratch/rust"
    remotes = root / "rclone/rclone.conf"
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
    # Use the normal Python sync builder. Pruning is outside this milestone.
    backup.run(backup.sync_command(cloud, "20000101-000000"))
    old = root / "nas/homes/bob/backups/cloud/second/versions/20000101-000000/keep.tmp"
    assert old.read_text() == "public"


if __name__ == "__main__":
    main()
