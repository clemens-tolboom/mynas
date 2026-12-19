"""Command line entry point for mynas."""

import argparse
import subprocess
import sys
from contextlib import nullcontext
from pathlib import Path
from typing import TextIO

from mynas import backup
from mynas import config as config_mod
from mynas.config import Config
from mynas.runlog import log_path, open_log, record

VERBOSE_DESTS = ("verbose", "verbose_backup", "verbose_sub")


def add_verbose(parser: argparse.ArgumentParser, dest: str) -> None:
    parser.add_argument(
        "-v",
        "--verbose",
        action="count",
        default=0,
        dest=dest,
        help="be verbose; repeat for more (-vv)",
    )


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="mynas", description="Backup to the LAN NAS.")
    parser.add_argument(
        "--config",
        type=Path,
        default=config_mod.DEFAULT_PATH,
        help="config file (default: %(default)s)",
    )
    add_verbose(parser, "verbose")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", help="check settings against the template and verify excludes")

    run = commands.add_parser("backup", help="sync home to the NAS")
    add_verbose(run, "verbose_backup")
    run.add_argument("--dry-run", action="store_true", help="print the rclone command only")
    run.add_argument("--source", type=Path, default=Path.home(), help="folder to back up")

    actions = run.add_subparsers(dest="backup_action")
    listing = actions.add_parser("list", help="list version stamps")
    add_verbose(listing, "verbose_sub")
    find = actions.add_parser("search", help="find a path in current and versions")
    add_verbose(find, "verbose_sub")
    find.add_argument("path", type=Path)

    return parser


def cmd_backup(args: argparse.Namespace, cfg: Config, verbose: int, log: TextIO | None) -> int:
    stamp_str = backup.stamp()
    command = backup.sync_command(
        args.source, cfg, stamp_str, verbosity=verbose, config_path=args.config
    )

    if args.dry_run:
        print(" ".join(command))
        return 0

    record(log, f"sync {args.source} -> {backup.current_path(cfg)} (version {stamp_str})")
    if verbose:
        print("+ " + " ".join(command), file=sys.stderr)

    backup.run(command, verbosity=verbose, log=log)
    removed = backup.prune(cfg, verbosity=verbose, log=log)

    print(f"ok: {args.source} -> {backup.current_path(cfg)}")
    print(f"changed files -> {backup.versions_path(cfg)}/{stamp_str}")
    for name in removed:
        print(f"pruned: {name}")
    return 0


def cmd_list(cfg: Config, verbose: int, log: TextIO | None) -> int:
    stamps = backup.list_versions(cfg, verbosity=verbose, log=log)
    if not stamps:
        print("no versions")
        return 0
    print("\n".join(stamps))
    return 0


def cmd_search(cfg: Config, path: Path, verbose: int, log: TextIO | None) -> int:
    hits = backup.search(cfg, path, verbosity=verbose, log=log)
    if not hits:
        record(log, f"not found: {path}")
        print(f"not found: {path}")
        return 1
    print("\n".join(hits))
    return 0


def run_backup(args: argparse.Namespace, cfg: Config, log: TextIO | None) -> int:
    verbose = sum(getattr(args, dest, 0) for dest in VERBOSE_DESTS) or cfg.log_verbosity
    action = args.backup_action or "sync"
    record(log, f"backup {action} started (verbosity={verbose})")
    try:
        if action == "list":
            code = cmd_list(cfg, verbose, log)
        elif action == "search":
            code = cmd_search(cfg, args.path, verbose, log)
        else:
            code = cmd_backup(args, cfg, verbose, log)
    except subprocess.CalledProcessError as err:
        message = f"rclone failed with {err.returncode}"
        record(log, f"backup {action} failed: {message}")
        print(err.stderr or message, file=sys.stderr)
        return 1
    except (ValueError, OSError) as err:
        record(log, f"backup {action} failed: {err}")
        print(err, file=sys.stderr)
        return 2
    record(log, f"backup {action} finished (exit={code})")
    return code


def check_settings(config_path: Path) -> bool:
    try:
        values = config_mod.parse(config_path.read_text())
    except FileNotFoundError:
        print(f"missing {config_path}")
        return False
    except (OSError, ValueError) as err:
        print(f"invalid {config_path}: {err}")
        return False

    ok = True
    try:
        cfg = config_mod.from_values(values, config_path)
    except ValueError as err:
        print(f"invalid {config_path}: {err}")
        ok = False
    else:
        print(f"ok      {config_path}")
        if cfg.log_enabled:
            print(f"log     {log_path()} (verbosity={cfg.log_verbosity})")

    try:
        missing = config_mod.missing_optional_settings(values)
    except (OSError, ValueError) as err:
        print(f"invalid {config_mod.TEMPLATE_PATH}: {err}")
        return False
    if missing:
        print(f"warning missing optional settings: {', '.join(missing)}")
    return ok


def cmd_check(config_path: Path) -> int:
    ok = check_settings(config_path)

    try:
        excludes = backup.default_exclude_file(config_path)
    except ValueError as err:
        print(f"invalid {err}")
        return 1
    if excludes.is_file():
        print(f"ok      {excludes}")
    else:
        print(f"missing {excludes}")
        ok = False
    return 0 if ok else 1


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "check":
        return cmd_check(args.config)

    try:
        cfg = config_mod.load(args.config)
    except FileNotFoundError:
        print(f"config not found: {args.config}", file=sys.stderr)
        return 2
    except ValueError as err:
        print(f"bad config: {err}", file=sys.stderr)
        return 2

    try:
        enabled = cfg.log_enabled and not args.dry_run
        with open_log() if enabled else nullcontext() as log:
            return run_backup(args, cfg, log)
    except OSError as err:
        print(f"cannot write backup log {log_path()}: {err}", file=sys.stderr)
        return 2
