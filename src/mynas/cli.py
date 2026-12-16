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

    copy = commands.add_parser("backup", help="copy a folder to the NAS")
    copy.add_argument("source", type=Path)
    copy.add_argument("--dry-run", action="store_true", help="print the rclone command only")

    return parser


def run_backup(args: argparse.Namespace, cfg: Config) -> int:
    try:
        command = backup.build_command(args.source, cfg)
    except ValueError as err:
        print(err, file=sys.stderr)
        return 2

    if args.dry_run:
        print(" ".join(command))
        return 0

    try:
        backup.backup(args.source, cfg)
    except subprocess.CalledProcessError as err:
        print(err.stderr or f"rclone failed with {err.returncode}", file=sys.stderr)
        return 1

    print(f"ok: {args.source} -> {backup.destination(cfg)}")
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
        return run_backup(args, cfg)
    return 2
