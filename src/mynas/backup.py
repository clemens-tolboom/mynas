"""Back up the home directory to the NAS, with current/ and versions/."""

import subprocess
import sys
from datetime import datetime, timedelta
from pathlib import Path

from mynas.config import Config

REMOTE = "nas"
STAMP_FORMAT = "%Y%m%d-%H%M%S"
EXCLUDE_DIR = Path(__file__).resolve().parents[2] / "config"


def rclone_flags(verbosity: int = 0) -> list[str]:
    """Map -v count to rclone verbosity flags."""
    if verbosity >= 2:
        return ["-vv"]
    if verbosity == 1:
        return ["-v"]
    return []


def stamp(now: datetime | None = None) -> str:
    """Version folder name for this run."""
    return (now or datetime.now()).strftime(STAMP_FORMAT)


def backup_root(cfg: Config) -> str:
    return f"{REMOTE}:{cfg.backup_path()}"


def current_path(cfg: Config) -> str:
    return f"{backup_root(cfg)}/current"


def versions_path(cfg: Config) -> str:
    return f"{backup_root(cfg)}/versions"


def default_exclude_file() -> Path:
    """Exclude file for this OS, from the repo's config/ folder."""
    if sys.platform == "darwin":
        name = "macos"
    elif sys.platform.startswith("linux"):
        name = "linux"
    else:
        raise ValueError(f"no exclude file for platform {sys.platform}")
    path = EXCLUDE_DIR / name / "backup-exclude.txt"
    if not path.is_file():
        raise FileNotFoundError(f"exclude file missing: {path}")
    return path


def sync_command(
    source: Path,
    cfg: Config,
    stamp_str: str,
    exclude_file: Path | None = None,
    verbosity: int = 0,
) -> list[str]:
    """The rclone sync command for one backup run."""
    if not source.is_dir():
        raise ValueError(f"not a directory: {source}")
    excludes = exclude_file or default_exclude_file()
    return [
        "rclone",
        "sync",
        str(source),
        current_path(cfg),
        "--backup-dir",
        f"{versions_path(cfg)}/{stamp_str}",
        "--exclude-from",
        str(excludes),
        "--create-empty-src-dirs",
        *rclone_flags(verbosity),
    ]


def _stderr(verbosity: int):
    """Live stderr when verbose, captured otherwise."""
    return None if verbosity else subprocess.PIPE


def run(command: list[str], verbosity: int = 0) -> None:
    """Run rclone; raise CalledProcessError on failure."""
    if verbosity:
        result = subprocess.run(command, check=False)
    else:
        result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        stderr = None if verbosity else result.stderr
        raise subprocess.CalledProcessError(result.returncode, command, stderr=stderr)


def list_versions(cfg: Config, verbosity: int = 0) -> list[str]:
    """Version folder names, sorted oldest first."""
    command = [
        "rclone",
        "lsf",
        "--dirs-only",
        f"{versions_path(cfg)}/",
        *rclone_flags(verbosity),
    ]
    result = subprocess.run(
        command,
        stdout=subprocess.PIPE,
        stderr=_stderr(verbosity),
        text=True,
    )
    if result.returncode != 0:
        if result.returncode == 3 or "not found" in (result.stderr or "").lower():
            return []
        raise subprocess.CalledProcessError(result.returncode, command, stderr=result.stderr)
    names = (line.strip().rstrip("/") for line in result.stdout.splitlines())
    return sorted(name for name in names if name)


def search(cfg: Config, path: Path, verbosity: int = 0) -> list[str]:
    """Where a home-relative path exists: current and/or version stamps."""
    target = path.expanduser().resolve()
    try:
        rel = target.relative_to(Path.home())
    except ValueError:
        raise ValueError(f"not inside home: {path}") from None
    if not rel.parts:
        raise ValueError("give a path inside home")

    places = [("current", current_path(cfg))]
    places += [
        (name, f"{versions_path(cfg)}/{name}") for name in list_versions(cfg, verbosity=verbosity)
    ]

    hits = []
    for label, base in places:
        result = subprocess.run(
            ["rclone", "lsf", f"{base}/{rel.as_posix()}", *rclone_flags(verbosity)],
            stdout=subprocess.PIPE,
            stderr=_stderr(verbosity),
            text=True,
        )
        if result.returncode == 0:
            hits.append(label)
    return hits


def prune(cfg: Config, now: datetime | None = None, verbosity: int = 0) -> list[str]:
    """Remove old and empty version folders; return what was removed."""
    stamp_names = list_versions(cfg, verbosity=verbosity)
    dated = []
    for name in stamp_names:
        try:
            when = datetime.strptime(name, STAMP_FORMAT)
        except ValueError:
            continue
        dated.append((when, name))

    removed: set[str] = set()

    cutoff = (now or datetime.now()) - timedelta(days=cfg.nas_prune_age_days or 0)
    if cfg.nas_prune_age_days is not None:
        removed.update(name for when, name in dated if when < cutoff)

    if cfg.nas_prune_count is not None:
        dated.sort()
        keep = max(cfg.nas_prune_count, 0)
        if keep == 0:
            removed.update(name for _, name in dated)
        else:
            removed.update(name for _, name in dated[:-keep])

    for name in sorted(removed):
        run(
            ["rclone", "purge", f"{versions_path(cfg)}/{name}", *rclone_flags(verbosity)],
            verbosity=verbosity,
        )

    kept = [name for _, name in dated if name not in removed]
    for name in kept:
        result = subprocess.run(
            ["rclone", "lsf", f"{versions_path(cfg)}/{name}", *rclone_flags(verbosity)],
            stdout=subprocess.PIPE,
            stderr=_stderr(verbosity),
            text=True,
        )
        if result.returncode == 0 and not result.stdout.strip():
            run(
                ["rclone", "purge", f"{versions_path(cfg)}/{name}", *rclone_flags(verbosity)],
                verbosity=verbosity,
            )
            removed.add(name)

    return sorted(removed)
