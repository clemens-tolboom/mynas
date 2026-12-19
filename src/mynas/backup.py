"""Back up the home directory to the NAS, with current/ and versions/."""

import subprocess
import sys
from datetime import datetime, timedelta
from pathlib import Path
from typing import TextIO

from mynas import config as config_mod
from mynas.config import Config
from mynas.runlog import log_path, record

REMOTE = "nas"
STAMP_FORMAT = "%Y%m%d-%H%M%S"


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


def exclude_name() -> str:
    """OS part of the runtime exclude file name."""
    if sys.platform == "darwin":
        return "macos"
    if sys.platform.startswith("linux"):
        return "linux"
    raise ValueError(f"no exclude file for platform {sys.platform}")


def default_exclude_file(config_path: Path | None = None) -> Path:
    """Exclude file next to the config file, e.g. backup-exclude-macos.txt."""
    config_path = config_path or config_mod.DEFAULT_PATH
    return config_path.parent / f"backup-exclude-{exclude_name()}.txt"


def sync_command(
    source: Path,
    cfg: Config,
    stamp_str: str,
    exclude_file: Path | None = None,
    verbosity: int = 0,
    config_path: Path | None = None,
) -> list[str]:
    """The rclone sync command for one backup run."""
    if not source.is_dir():
        raise ValueError(f"not a directory: {source}")
    excludes = exclude_file or default_exclude_file(config_path)
    if not excludes.is_file():
        raise FileNotFoundError(f"exclude file missing: {excludes}")
    # The log changes during sync, even if a custom exclude file omits it.
    log_filter = []
    if cfg.log_enabled:
        root = source.resolve()
        path = log_path().resolve()
        if path.is_relative_to(root):
            log_filter = ["--exclude", f"/{path.relative_to(root).as_posix()}"]
    return [
        "rclone",
        "sync",
        str(source),
        current_path(cfg),
        "--backup-dir",
        f"{versions_path(cfg)}/{stamp_str}",
        "--exclude-from",
        str(excludes),
        *log_filter,
        "--create-empty-src-dirs",
        *rclone_flags(verbosity),
    ]


def run(command: list[str], verbosity: int = 0, log: TextIO | None = None) -> None:
    """Run rclone; raise CalledProcessError on failure."""
    if verbosity and log is not None:
        # A sync can run for hours. Stream diagnostics to both destinations.
        with subprocess.Popen(command, stderr=subprocess.PIPE, text=True, errors="replace") as proc:
            assert proc.stderr is not None
            for line in proc.stderr:
                log.write(line)
                sys.stderr.write(line)
            code = proc.wait()
        if code:
            raise subprocess.CalledProcessError(code, command)
        return
    if verbosity:
        result = subprocess.run(command, check=False)
    else:
        result = subprocess.run(command, capture_output=True, text=True)
        if result.stderr and log is not None:
            log.write(result.stderr)
    if result.returncode != 0:
        stderr = None if verbosity else result.stderr
        raise subprocess.CalledProcessError(result.returncode, command, stderr=stderr)


def _lsf(args: list[str], verbosity: int, log: TextIO | None) -> subprocess.CompletedProcess[str]:
    """Keep directory listings separate from rclone diagnostics."""
    result = subprocess.run(
        ["rclone", "lsf", *args, *rclone_flags(verbosity)],
        stdout=subprocess.PIPE,
        stderr=None if verbosity and log is None else subprocess.PIPE,
        text=True,
    )
    if log is not None and result.stderr:
        log.write(result.stderr)
        if verbosity:
            sys.stderr.write(result.stderr)
    return result


def list_versions(cfg: Config, verbosity: int = 0, log: TextIO | None = None) -> list[str]:
    """Version folder names, sorted oldest first."""
    result = _lsf(["--dirs-only", f"{versions_path(cfg)}/"], verbosity, log)
    if result.returncode != 0:
        if result.returncode == 3 or "directory not found" in (result.stderr or "").lower():
            return []
        raise subprocess.CalledProcessError(
            result.returncode, result.args, stderr=None if verbosity else result.stderr
        )
    names = (line.strip().rstrip("/") for line in result.stdout.splitlines())
    return sorted(name for name in names if name)


def search(cfg: Config, path: Path, verbosity: int = 0, log: TextIO | None = None) -> list[str]:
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
        (name, f"{versions_path(cfg)}/{name}")
        for name in list_versions(cfg, verbosity=verbosity, log=log)
    ]

    hits = []
    for label, base in places:
        result = _lsf([f"{base}/{rel.as_posix()}"], verbosity, log)
        if result.returncode == 0:
            hits.append(label)
    return hits


def prune(
    cfg: Config, now: datetime | None = None, verbosity: int = 0, log: TextIO | None = None
) -> list[str]:
    """Remove old and empty version folders; return what was removed."""
    stamp_names = list_versions(cfg, verbosity=verbosity, log=log)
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

    def purge(name: str) -> None:
        run(
            ["rclone", "purge", f"{versions_path(cfg)}/{name}", *rclone_flags(verbosity)],
            verbosity=verbosity,
            log=log,
        )
        record(log, f"pruned {name}")

    for name in sorted(removed):
        purge(name)

    kept = [name for _, name in dated if name not in removed]
    for name in kept:
        result = _lsf([f"{versions_path(cfg)}/{name}"], verbosity, log)
        if result.returncode == 0 and not result.stdout.strip():
            purge(name)
            removed.add(name)

    return sorted(removed)
