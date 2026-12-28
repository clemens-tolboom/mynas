"""Command line entry point for mynas."""

import argparse
import shlex
import subprocess
import sys
from contextlib import nullcontext
from pathlib import Path
from typing import TextIO

from mynas import __version__, backup, summary
from mynas import config as config_mod
from mynas.config import Config
from mynas.runlog import log_path, open_log, record
from mynas.sources import Discovery, Source, discover_sources, load_source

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
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument(
        "--config",
        type=Path,
        default=config_mod.DEFAULT_PATH,
        help="config file (default: %(default)s)",
    )
    add_verbose(parser, "verbose")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="show backup IDs for --source and mark inactive backups")
    commands.add_parser("check", help="check settings and excludes, and show inactive sources")
    history = commands.add_parser("summary", help="show the latest backup from the local log")
    mode = history.add_mutually_exclusive_group()
    mode.add_argument("--list", action="store_true", help="list backup sessions")
    mode.add_argument("--all", action="store_true", help="show every session")
    mode.add_argument("--date", metavar="YYYYMMDD", help="select by local start date")
    mode.add_argument("--session", metavar="ID", help="select an ID from summary --list")

    run = commands.add_parser(
        "backup", help="show backup IDs, or back up --source / --all in SOURCES order"
    )
    add_verbose(run, "verbose_backup")
    run.add_argument("--all", action="store_true", help="back up all sources listed in SOURCES")
    run.add_argument(
        "--dry-run", action="store_true", help="preview a backup, requires --all or --source"
    )

    actions = run.add_subparsers(dest="backup_action")
    listing = actions.add_parser("list", help="list version stamps")
    add_verbose(listing, "verbose_sub")
    find = actions.add_parser("search", help="find a path in current and versions")
    add_verbose(find, "verbose_sub")
    find.add_argument("path", type=Path)

    for command in (run, listing, find):
        command.add_argument(
            "--source",
            action="append",
            dest="sources" if command is run else "action_sources",
            default=[],
            metavar="KIND/NAME",
            help="repeat to select multiple entries in SOURCES order",
        )
    return parser


def sync(source: Source, dry_run: bool, verbose: int, log: TextIO | None) -> None:
    stamp = backup.stamp()
    command = backup.sync_command(source, stamp, verbosity=verbose)
    if dry_run:
        print(shlex.join(command))
        return

    target = backup.current_path(source)
    record(log, f"sync {source.origin} -> {target} (version {stamp})")
    if verbose:
        print("+ " + shlex.join(command), file=sys.stderr)

    backup.run(command, verbosity=verbose, log=log)
    removed = backup.prune(source, verbosity=verbose, log=log)

    if verbose >= 2:
        print(f"ok: {source.origin} -> {target}")
        print(f"version directory -> {backup.versions_path(source)}/{stamp}")
    for name in removed:
        print(f"pruned: {source.name} {name}")


def run_backup(
    args: argparse.Namespace, cfg: Config, names: tuple[str, ...], log: TextIO | None
) -> int:
    flags = sum(getattr(args, dest, 0) for dest in VERBOSE_DESTS)
    verbose = min(flags, 2) if flags else cfg.log_verbosity
    action = args.backup_action or "sync"
    session = summary.Session.begin(log) if action == "sync" and not args.dry_run else None
    failures = []
    code = 0
    found = False
    for name in names:
        started = f"backup {action} started for {name} (verbosity={verbose})"
        if session:
            at = summary.now()
            session.update(at, name, "started")
            session.event(log, at, started)
        else:
            record(log, started)
        try:
            source = load_source(cfg, name)
            label = f"{name} " if len(names) > 1 else ""
            if action == "list":
                stamps = backup.list_versions(source, verbosity=verbose, log=log)
                for stamp in stamps or ["no versions"]:
                    print(f"{label}{stamp}")
            elif action == "search":
                hits = backup.search(source, args.path, verbosity=verbose, log=log)
                for hit in hits:
                    found = True
                    print(f"{label}{hit}")
                record(log, f"{name} search matches: {len(hits)}")
            else:
                sync(source, args.dry_run, verbose, log)
        except subprocess.CalledProcessError as err:
            message = f"rclone failed with {err.returncode}"
            if err.stderr:
                message += f": {err.stderr.strip()}"
            code = max(code, 1)
        except (ValueError, OSError) as err:
            message = str(err)
            code = 2
        else:
            message = None

        if message is not None:
            failures.append(name)
            print(f"{name}: {message}", file=sys.stderr)
            outcome = f"backup {action} failed for {name}: {message}"
        else:
            outcome = f"backup {action} finished (exit=0) for {name}"
        if session:
            at = summary.now()
            session.update(at, name, "finished" if message is None else "failed")
            session.event(log, at, outcome)
        else:
            record(log, outcome)

    if failures:
        print(f"failed sources: {', '.join(failures)}", file=sys.stderr)
    elif action == "search" and not found:
        print(f"not found: {args.path}")
        return 1
    if session:
        session.stop = summary.now()
        session.event(log, session.stop, "end")
        print(session.render())
    return code


def print_unlisted(found: Discovery, *, inactive_prefix: str) -> None:
    for name in found.inactive:
        print(f"{inactive_prefix}{name} (inactive)")
    for name, missing in found.incomplete:
        print(f"warning {name}: missing {', '.join(missing)}")


def cmd_list(cfg: Config) -> int:
    try:
        found = discover_sources(cfg)
    except OSError as err:
        print(f"cannot list sources: {err}", file=sys.stderr)
        return 2

    print("Backups")
    for name in cfg.sources:
        print(f"  {name}")
    print_unlisted(found, inactive_prefix="  ")
    return 0


def cmd_check(config_path: Path) -> int:
    try:
        values = config_mod.parse(config_path.read_text())
    except FileNotFoundError:
        print(f"missing {config_path}")
        return 1
    except (OSError, ValueError) as err:
        print(f"invalid {config_path}: {err}")
        return 1

    ok = True
    try:
        missing = config_mod.missing_optional_settings(values)
        if missing:
            print(f"warning missing optional settings: {', '.join(missing)}")
    except (OSError, ValueError) as err:
        print(f"invalid {config_mod.TEMPLATE_PATH}: {err}")
        ok = False

    try:
        cfg = config_mod.from_values(values, config_path)
    except ValueError as err:
        print(f"invalid {config_path}: {err}")
        return 1

    print(f"ok      {config_path}")
    if cfg.log_enabled:
        print(f"log     {log_path()} (verbosity={cfg.log_verbosity})")
    for name in cfg.sources:
        try:
            source = load_source(cfg, name)
            source.check_inputs()
        except (ValueError, OSError) as err:
            print(f"invalid {name}: {err}")
            ok = False
        else:
            print(f"ok      {name} ({source.owner}): {source.origin} -> {source.destination}")
            for path in source.exclude_files:
                if path == source.excludes:
                    print(f"ok      .../{path.name}")
                else:
                    print(f"ok      {path.relative_to(cfg.directory)}")
    try:
        found = discover_sources(cfg)
    except OSError as err:
        print(f"cannot list sources: {err}", file=sys.stderr)
        return 1
    if found.inactive or found.incomplete:
        print()
        print_unlisted(found, inactive_prefix="warn    ")
    return 0 if ok else 1


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "summary":
        try:
            print(summary.summarize(log_path(), args))
        except (OSError, ValueError) as err:
            print(f"summary: {err}", file=sys.stderr)
            return 2
        return 0
    if args.command == "check":
        return cmd_check(args.config)
    if args.command == "backup" and args.dry_run:
        if args.backup_action:
            print("--dry-run applies only to backup syncs", file=sys.stderr)
            return 2
        if not args.all and not args.sources:
            print("Please specify --all or --source <ID>.", file=sys.stderr)
            print("Run 'mynas list' to see available sources.", file=sys.stderr)
            return 2

    try:
        cfg = config_mod.load(args.config)
    except FileNotFoundError:
        print(f"config not found: {args.config}", file=sys.stderr)
        return 2
    except (OSError, ValueError) as err:
        print(f"bad config: {err}", file=sys.stderr)
        return 2

    if args.command == "list":
        return cmd_list(cfg)

    # argparse parses selectors before and after list/search separately.
    requested = args.sources + getattr(args, "action_sources", [])
    if args.all and requested:
        print("--all and --source cannot be combined", file=sys.stderr)
        return 2
    if not (args.backup_action or args.all or requested):
        return cmd_list(cfg)

    selected = set()
    for name in requested:
        if name not in cfg.sources:
            print(f"'{name}' is not listed in SOURCES", file=sys.stderr)
            return 2
        if name in selected:
            print(f"duplicate --source: {name}", file=sys.stderr)
            return 2
        selected.add(name)
    names = tuple(name for name in cfg.sources if not selected or name in selected)
    try:
        enabled = cfg.log_enabled and not args.dry_run
        with open_log() if enabled else nullcontext() as log:
            return run_backup(args, cfg, names, log)
    except OSError as err:
        print(f"cannot write backup log {log_path()}: {err}", file=sys.stderr)
        return 2
