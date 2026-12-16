"""Command line entry point for mynas."""

import argparse
import subprocess
import sys
from pathlib import Path

from mynas import backup
from mynas import config as config_mod
from mynas.config import Config


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="mynas", description="Backup to the LAN NAS.")
    parser.add_argument(
        "--config",
        type=Path,
        default=config_mod.DEFAULT_PATH,
        help="config file (default: %(default)s)",
    )
    commands = parser.add_subparsers(dest="command", required=True)

    run = commands.add_parser("backup", help="sync home to the NAS")
    run.add_argument("--dry-run", action="store_true", help="print the rclone command only")
    run.add_argument("--source", type=Path, default=Path.home(), help="folder to back up")

    actions = run.add_subparsers(dest="backup_action")
    actions.add_parser("list", help="list version stamps")
    find = actions.add_parser("search", help="find a path in current and versions")
    find.add_argument("path", type=Path)

    return parser


def cmd_backup(args: argparse.Namespace, cfg: Config) -> int:
    stamp_str = backup.stamp()
    try:
        command = backup.sync_command(args.source, cfg, stamp_str)
    except (ValueError, FileNotFoundError) as err:
        print(err, file=sys.stderr)
        return 2

    if args.dry_run:
        print(" ".join(command))
        return 0

    try:
        backup.run(command)
        removed = backup.prune(cfg)
    except subprocess.CalledProcessError as err:
        print(err.stderr or f"rclone failed with {err.returncode}", file=sys.stderr)
        return 1

    print(f"ok: {args.source} -> {backup.current_path(cfg)}")
    print(f"changed files -> {backup.versions_path(cfg)}/{stamp_str}")
    for name in removed:
        print(f"pruned: {name}")
    return 0


def cmd_list(cfg: Config) -> int:
    try:
        stamps = backup.list_versions(cfg)
    except subprocess.CalledProcessError as err:
        print(err.stderr or "rclone failed", file=sys.stderr)
        return 1
    if not stamps:
        print("no versions")
        return 0
    print("\n".join(stamps))
    return 0


def cmd_search(cfg: Config, path: Path) -> int:
    try:
        hits = backup.search(cfg, path)
    except ValueError as err:
        print(err, file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as err:
        print(err.stderr or "rclone failed", file=sys.stderr)
        return 1
    if not hits:
        print(f"not found: {path}")
        return 1
    print("\n".join(hits))
    return 0


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)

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
            return cmd_list(cfg)
        if args.backup_action == "search":
            return cmd_search(cfg, args.path)
        return cmd_backup(args, cfg)
    return 2
