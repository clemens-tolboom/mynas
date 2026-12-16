"""Make a backup: rclone copy from a local folder to the NAS."""

import subprocess
from pathlib import Path

from mynas.config import Config

REMOTE = "nas"


def destination(cfg: Config) -> str:
    """rclone destination for this machine."""
    return f"{REMOTE}:{cfg.backup_path()}"


def build_command(source: Path, cfg: Config) -> list[str]:
    """Build the rclone copy command, without running it."""
    if not source.is_dir():
        raise ValueError(f"not a directory: {source}")
    return ["rclone", "copy", str(source), destination(cfg), "--create-empty-src-dirs"]


def backup(source: Path, cfg: Config) -> subprocess.CompletedProcess:
    """Copy source to the NAS. Raises if rclone fails."""
    command = build_command(source, cfg)
    return subprocess.run(command, capture_output=True, text=True, check=True)
