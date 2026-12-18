"""Command line entry point for mynas."""

import argparse
import subprocess
import sys
from pathlib import Path

from mynas import backup
from mynas import config as config_mod
from mynas.config import Config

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
    commands.add_parser("check", help="check the required config files exist")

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


def cmd_backup(args: argparse.Namespace, cfg: Config, verbose: int) -> int:
    stamp_str = backup.stamp()
    try:
        command = backup.sync_command(
            args.source, cfg, stamp_str, verbosity=verbose, config_path=args.config
        )
    except (ValueError, FileNotFoundError) as err:
        print(err, file=sys.stderr)
        return 2

    if args.dry_run:
        print(" ".join(command))
        return 0

    if verbose:
        print("+ " + " ".join(command), file=sys.stderr)

    try:
        backup.run(command, verbosity=verbose)
        removed = backup.prune(cfg, verbosity=verbose)
    except subprocess.CalledProcessError as err:
        print(err.stderr or f"rclone failed with {err.returncode}", file=sys.stderr)
        return 1

    print(f"ok: {args.source} -> {backup.current_path(cfg)}")
    print(f"changed files -> {backup.versions_path(cfg)}/{stamp_str}")
    for name in removed:
        print(f"pruned: {name}")
    return 0


def cmd_list(cfg: Config, verbose: int) -> int:
    try:
        stamps = backup.list_versions(cfg, verbosity=verbose)
    except subprocess.CalledProcessError as err:
        print(err.stderr or f"rclone failed with {err.returncode}", file=sys.stderr)
        return 1
    if not stamps:
        print("no versions")
        return 0
    print("\n".join(stamps))
    return 0


def cmd_search(cfg: Config, path: Path, verbose: int) -> int:
    try:
        hits = backup.search(cfg, path, verbosity=verbose)
    except ValueError as err:
        print(err, file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as err:
        print(err.stderr or f"rclone failed with {err.returncode}", file=sys.stderr)
        return 1
    if not hits:
        print(f"not found: {path}")
        return 1
    print("\n".join(hits))
    return 0


def cmd_check(config_path: Path) -> int:
    ok = True
    try:
        config_mod.load(config_path)
    except FileNotFoundError:
        print(f"missing {config_path}")
        ok = False
    except ValueError as err:
        print(f"invalid {config_path}: {err}")
        ok = False
    else:
        print(f"ok      {config_path}")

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

    verbose = sum(getattr(args, dest, 0) or 0 for dest in VERBOSE_DESTS)

    try:
        cfg = config_mod.load(args.config)
    except FileNotFoundError:
        print(f"config not found: {args.config}", file=sys.stderr)
        return 2
    except ValueError as err:
        print(f"bad config: {err}", file=sys.stderr)
        return 2

    if args.command == "backup":
        if args.backup_action == "list":
            return cmd_list(cfg, verbose)
        if args.backup_action == "search":
            return cmd_search(cfg, args.path, verbose)
        return cmd_backup(args, cfg, verbose)
    return 2
