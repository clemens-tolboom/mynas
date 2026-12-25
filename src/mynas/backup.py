"""Sync, search and prune one source at a time."""

import re
import subprocess
import sys
from datetime import datetime, timedelta
from pathlib import Path
from typing import TextIO

from mynas.runlog import log_path, record
from mynas.sources import Source

STAMP_FORMAT = "%Y%m%d-%H%M%S"
DUPLICATE_FILE = re.compile(
    r"^(?:\d{4}/\d\d/\d\d \d\d:\d\d:\d\d )?NOTICE: .+: Duplicate object found in source - ignoring$"
)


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


def current_path(source: Source) -> str:
    return f"{source.destination}/current"


def versions_path(source: Source) -> str:
    return f"{source.destination}/versions"


def sync_command(source: Source, stamp_str: str, verbosity: int = 0) -> list[str]:
    """The rclone sync command for one backup run."""
    source.check_inputs()
    filters = []
    for path in source.exclude_files:
        filters.extend(["--exclude-from", str(path)])
    # The log changes during sync, even if a custom exclude file omits it.
    if source.config.log_enabled and isinstance(source.origin, Path):
        root = source.origin.resolve()
        path = log_path().resolve()
        if path.is_relative_to(root):
            filters.extend(["--exclude", f"/{path.relative_to(root).as_posix()}"])
    return [
        "rclone",
        "sync",
        str(source.origin),
        current_path(source),
        "--backup-dir",
        f"{versions_path(source)}/{stamp_str}",
        *filters,
        "--create-empty-src-dirs",
        *rclone_flags(verbosity),
    ]


def run(command: list[str], verbosity: int = 0, log: TextIO | None = None) -> None:
    """Run rclone; raise CalledProcessError on failure."""
    if log is not None:
        # A sync can run for hours. Stream diagnostics to both destinations.
        summarize = verbosity < 2 and command[1:2] == ["sync"]
        duplicates = 0
        with subprocess.Popen(command, stderr=subprocess.PIPE, text=True, errors="replace") as proc:
            assert proc.stderr is not None
            for line in proc.stderr:
                log.write(line)
                if summarize and DUPLICATE_FILE.match(line):
                    duplicates += 1
                    if duplicates > 1:
                        continue
                sys.stderr.write(line)
            code = proc.wait()
        if duplicates > 1:
            message = (
                f"NOTICE: {command[2].removesuffix(':')}: Skipped {duplicates} "
                "duplicate source files in total. "
                "See mynas.log for all paths."
            )
            print(message, file=sys.stderr)
            record(log, message)
        if code:
            raise subprocess.CalledProcessError(code, command)
        return
    if verbosity:
        result = subprocess.run(command, check=False)
    else:
        result = subprocess.run(command, capture_output=True, text=True)
        if result.stderr and result.returncode == 0:
            sys.stderr.write(result.stderr)
    if result.returncode != 0:
        stderr = None if verbosity else result.stderr
        raise subprocess.CalledProcessError(result.returncode, command, stderr=stderr)


def _lsf(args: list[str], verbosity: int, log: TextIO | None) -> subprocess.CompletedProcess[str]:
    """Keep directory listings separate from rclone diagnostics."""
    result = subprocess.run(
        ["rclone", "lsf", *args, *rclone_flags(verbosity)],
        capture_output=True,
        text=True,
    )
    # Missing history and search misses are normal. Let callers classify
    # nonzero exits before the CLI reports a failure with its diagnostics.
    if result.stderr and result.returncode == 0:
        sys.stderr.write(result.stderr)
        if log is not None:
            log.write(result.stderr)
    return result


def list_versions(source: Source, verbosity: int = 0, log: TextIO | None = None) -> list[str]:
    """Version folder names, sorted oldest first."""
    result = _lsf(["--dirs-only", f"{versions_path(source)}/"], verbosity, log)
    if result.returncode != 0:
        if result.returncode == 3 or "directory not found" in (result.stderr or "").lower():
            return []
        result.check_returncode()
    names = (line.strip().rstrip("/") for line in result.stdout.splitlines())
    return sorted(name for name in names if name)


def search(source: Source, path: Path, verbosity: int = 0, log: TextIO | None = None) -> list[str]:
    """Look up a path relative to the source, independent of the working directory."""
    rel = path
    if path.is_absolute():
        if not isinstance(source.origin, Path):
            raise ValueError("cloud searches require a source-relative path")
        try:
            rel = path.resolve().relative_to(source.origin.resolve())
        except ValueError:
            raise ValueError(f"not inside {source.origin}: {path}") from None
    if not rel.parts or ".." in rel.parts:
        raise ValueError("give a path inside the source")

    places = [("current", current_path(source))]
    places += [
        (name, f"{versions_path(source)}/{name}")
        for name in list_versions(source, verbosity=verbosity, log=log)
    ]

    hits = []
    for label, base in places:
        result = _lsf([f"{base}/{rel.as_posix()}"], verbosity, log)
        if result.returncode == 0:
            hits.append(label)
        elif result.returncode not in (3, 4):
            result.check_returncode()
    return hits


def prune(
    source: Source, now: datetime | None = None, verbosity: int = 0, log: TextIO | None = None
) -> list[str]:
    """Remove old and empty version folders; return what was removed."""
    cfg = source.config
    stamp_names = list_versions(source, verbosity=verbosity, log=log)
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
            ["rclone", "purge", f"{versions_path(source)}/{name}", *rclone_flags(verbosity)],
            verbosity=verbosity,
            log=log,
        )
        record(log, f"pruned {name}")

    for name in sorted(removed):
        purge(name)

    kept = [name for _, name in dated if name not in removed]
    for name in kept:
        result = _lsf([f"{versions_path(source)}/{name}"], verbosity, log)
        result.check_returncode()
        if not result.stdout.strip():
            purge(name)
            removed.add(name)

    return sorted(removed)
