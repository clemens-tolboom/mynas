#!/usr/bin/env python3
"""Check backup conditions once. Only --run can start a backup."""

import argparse
import fcntl
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path
from urllib.parse import urlencode


def notify(event, **counts):
    """Optional macOS display only. Never send paths, credentials or command output."""
    if sys.platform != "darwin":
        return
    config = Path.home() / ".hammerspoon"
    if not any(
        (config / name).is_file() for name in ("Spoons/MyNas.spoon/init.lua", "mynas_notify.lua")
    ):
        return
    url = "hammerspoon://mynas?" + urlencode({"event": event, **counts})
    try:
        subprocess.run(
            ["/usr/bin/open", "-g", "-b", "org.hammerspoon.Hammerspoon", url],
            check=True,
            timeout=3,
            stdin=subprocess.DEVNULL,
        )
    except (OSError, subprocess.SubprocessError) as error:
        print(f"[WARN] Hammerspoon notification failed: {error}", file=sys.stderr)


def output(*args):
    return subprocess.check_output(args, text=True, timeout=20, env={**os.environ, "LC_ALL": "C"})


# 1. Accept Ethernet or the exact Wi-Fi name on the default route.
def linux_network(ssid):
    route = output("ip", "-4", "route", "show", "default")
    match = re.search(r"\bdev (\S+)", route)
    if not match:
        return False, "No default route"
    device = match[1]
    kind = output("nmcli", "-g", "GENERAL.TYPE", "device", "show", device).strip()
    if kind != "wifi":
        return kind == "ethernet", f"{device} ({kind})"

    networks = output(
        "nmcli",
        "-t",
        "-e",
        "no",
        "-f",
        "IN-USE,SSID",
        "device",
        "wifi",
        "list",
        "ifname",
        device,
        "--rescan",
        "no",
    )
    active = next((line[2:] for line in networks.splitlines() if line.startswith("*:")), "")
    return active == ssid, f"{device} Wi-Fi {active or 'unknown'}"


def mac_network(ssid):
    route = output("/sbin/route", "-n", "get", "default")
    ports = output("/usr/sbin/networksetup", "-listallhardwareports")
    for kind, device in re.findall(r"Hardware Port: (.+)\nDevice: (\S+)", ports):
        if not re.search(rf"interface: {re.escape(device)}$", route, re.M):
            continue
        if kind != "Wi-Fi":
            return "Ethernet" in kind, f"{device} ({kind})"

        summary = output("/usr/sbin/ipconfig", "getsummary", device)
        match = re.search(r"^[ \t]*SSID : (.+)$", summary, re.M)
        if not match or match[1] == "<redacted>":
            return False, "macOS did not disclose the Wi-Fi name"
        return match[1] == ssid, f"{device} Wi-Fi {match[1]}"
    return False, "Unknown default interface"


# 2. Keep schedulers apart while checking due times and updating success stamps.
def try_lock(lock):
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


def backup_available(state):
    # Advisory check only. The CLI acquires this lock again before any transfer.
    try:
        with (state / "transfer.lock").open("r") as lock:
            fcntl.flock(lock, fcntl.LOCK_SH | fcntl.LOCK_NB)
    except FileNotFoundError:
        return True
    except BlockingIOError:
        return False
    return True


def report(ok, message):
    print("[OK]" if ok else "[SKIP]", message, flush=True)


# 3. Use mynas's active source list, excluding inactive and incomplete entries.
def active_sources(binary):
    lines = output(binary, "list").splitlines()
    if not lines or lines[0] != "Backups":
        raise ValueError("Unexpected output from mynas list")
    for line in lines[1:]:
        if line.startswith("warning "):
            print(line, file=sys.stderr)
            continue
        if line.endswith(" (inactive)"):
            continue
        source = line.strip()
        if not re.fullmatch(r"(device|cloud)/[^/]+", source):
            raise ValueError(f"Unexpected source in mynas list: {line}")
        yield source


def due_sources(args, state):
    due = []
    for source in active_sources(args.mynas):
        kind, name = source.split("/")
        hours = args.device_hours if kind == "device" else args.cloud_hours
        stamp = state / f"scheduled-success-{kind}-{name}"
        # The previous scheduler recorded a single success for backup --all.
        previous = stamp if stamp.exists() else state / "scheduled-success"
        try:
            remaining = previous.stat().st_mtime + hours * 3600 - time.time()
        except FileNotFoundError:
            remaining = 0

        if remaining <= 0:
            report(True, f"{source} due (interval {hours}h)")
            due.append((source, stamp))
        else:
            report(False, f"{source} due in {math.ceil(remaining / 60)} min")
    return due


# 4. Check read access using the user's existing rclone credentials.
def nas_readable(probe_path):
    result = subprocess.run(
        ["rclone", "lsd", probe_path, "--low-level-retries", "1", "--retries", "1"],
        stdout=subprocess.DEVNULL,
        stdin=subprocess.DEVNULL,
        timeout=30,
    )
    return result.returncode == 0


def session_results(stdout, due):
    """Validate the entire response before changing any timers."""
    session = json.loads(stdout)
    if not isinstance(session, dict) or not isinstance(session.get("sources"), list):
        raise ValueError("expected a backup session")
    results = {}
    for row in session["sources"]:
        name = row["source"]
        status = row["status"]
        if name in results or status not in ("OK", "FAILED", "INCOMPLETE"):
            raise ValueError(f"unexpected result for {name}")
        finished = None
        if status == "OK":
            stop = datetime.fromisoformat(row["stop"])
            if stop.tzinfo is None:
                raise ValueError(f"missing time zone for {name}")
            finished = stop.timestamp()
        results[name] = (status, finished)
    if results.keys() != {source for source, _ in due}:
        raise ValueError("reported sources differ from the requested sources")
    return session["id"], results


def run_sources(args, due, lock=None):
    if not due:
        if args.dry_run:
            notify("preview", count=0)
        return 0
    command = [args.mynas, "backup"]
    for source, _ in due:
        command.extend(["--source", source])
    if args.dry_run:
        code = subprocess.run([*command, "--dry-run"]).returncode
        notify("preview_failed" if code else "preview", count=len(due))
        return code
    if not args.run:
        print("Would run", *command, "--json")
        return 0

    notify("running", count=len(due))
    started = time.monotonic()
    result = subprocess.run(
        [*command, "--json"], pass_fds=(lock.fileno(),), stdout=subprocess.PIPE, text=True
    )
    if result.returncode == 75:
        notify("busy")
        report(False, "Another transfer started. Timers unchanged.")
        return 0
    try:
        session_id, results = session_results(result.stdout, due)
    except (ValueError, KeyError, TypeError, OverflowError) as error:
        print(f"[FAIL] Invalid backup JSON: {error}. Timers unchanged.", file=sys.stderr)
        notify("invalid")
        return result.returncode or 1

    print(f"[INFO] Backup session: {session_id}")
    code = result.returncode
    for source, stamp in due:
        status, finished = results[source]
        print(f"[{status}] {source}")
        if finished is None:
            code = code or 1
        else:
            stamp.touch()
            os.utime(stamp, (finished, finished))
    notify(
        "failed" if code else "done",
        count=len(due),
        ok=sum(status == "OK" for status, _ in results.values()),
        seconds=int(time.monotonic() - started),
    )
    return code


def show_settings(args, state):
    mode = "offline preview" if args.dry_run else "run" if args.run else "check only"
    print(f"[INFO] Mode: {mode}")
    print(f"[INFO] Scheduler config: {args.config}")
    print(f"[INFO] mynas: {args.mynas}")
    print(f"[INFO] Schedule state: {state}")
    print(f"[INFO] Intervals: device {args.device_hours}h, cloud {args.cloud_hours}h")
    if not args.dry_run:
        policy = "any network" if args.stationary else f"Ethernet or Wi-Fi {args.ssid!r}"
        print(f"[INFO] STATIONARY={str(args.stationary).lower()} allows {policy}")
        print(f"[INFO] NAS read probe: {args.nas_probe_path}")
    sys.stdout.flush()


def check_once(args, state):
    show_settings(args, state)
    if args.dry_run:
        print("[INFO] Offline preview of due sources. No network or lock checks.", flush=True)
        return run_sources(args, due_sources(args, state))

    if args.stationary:
        allowed = True
    else:
        network = mac_network if sys.platform == "darwin" else linux_network
        try:
            allowed, description = network(args.ssid)
        except (OSError, subprocess.SubprocessError) as error:
            if args.run:
                raise
            allowed, description = False, str(error)
        report(allowed, description)
        if not allowed:
            if args.run:
                notify("network")
                report(False, "Network requirement not met. No NAS probe or backups started.")
                return 0
            print("[INFO] Network requirement not met. Continuing diagnostics only.", flush=True)

    state.mkdir(parents=True, exist_ok=True)
    with (state / "schedule.lock").open("a") as lock:
        if not try_lock(lock):
            notify("locked")
            report(False, f"Another scheduler holds {lock.name}")
            return 0
        report(True, f"Scheduler lock acquired: {lock.name}")
        available = backup_available(state)
        report(available, "No transfer running" if available else "Another transfer is running")
        if args.run and not available:
            notify("busy")
            return 0
        due = due_sources(args, state)
        if args.run and not due:
            notify("idle")
            report(False, "NAS probe skipped")
            return 0

        if not nas_readable(args.nas_probe_path):
            notify("nas")
            print(f"[FAIL] Cannot read {args.nas_probe_path}", file=sys.stderr)
            return 1
        report(True, f"NAS read access to {args.nas_probe_path}")
        if not args.run:
            notify(
                "network" if not allowed else "busy" if not available else "check", count=len(due)
            )
        if not (allowed and available and due):
            return 0

        return run_sources(args, due, lock)


def positive_hours(value):
    hours = int(value)
    if hours < 1:
        raise argparse.ArgumentTypeError("expected a positive number of hours")
    return hours


SETTINGS = {"STATIONARY", "SSID", "NAS_PROBE_PATH", "MYNAS", "DEVICE_HOURS", "CLOUD_HOURS"}


def load_settings(path):
    settings = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        key, _, value = line.partition("=")
        key, value = key.strip(), value.strip()
        if value.startswith(("'", '"')):
            if len(value) < 2 or value[-1] != value[0]:
                raise ValueError(f"{path}:{number}: unmatched quote")
            value = value[1:-1]
        if key not in SETTINGS or not value:
            raise ValueError(f"{path}:{number}: unknown or empty setting {key}")
        if key == "MYNAS" and "/" in value:
            value = str(path.parent / Path(value).expanduser())
        settings[key] = value

    missing = SETTINGS - settings.keys()
    if missing:
        raise ValueError(f"{path}: missing {', '.join(sorted(missing))}")
    if settings["STATIONARY"].lower() not in ("true", "false"):
        raise ValueError(f"{path}: STATIONARY must be true or false")
    return settings


def find_binary(script):
    installed = shutil.which("mynas")
    if installed:
        return installed
    sibling = script.with_name("mynas")
    if sibling.is_file():
        return str(sibling)
    return str(script.parent.parent / "dist/mynas")


def parse_args(argv=None):
    home = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    default = home / "mynas/schedules.env"
    parser = argparse.ArgumentParser(
        description=(
            "By default, check once without starting a backup. "
            "Diagnostics probe the NAS even if the network check fails. "
            "Each source is due initially and after its interval since its last scheduled success."
        ),
        epilog="Command-line options override the selected file. Only --run starts backups.",
        allow_abbrev=False,
    )
    parser.add_argument(
        "--config",
        type=Path,
        default=default,
        help="complete scheduler settings file (default: %(default)s)",
    )
    parser.add_argument(
        "--stationary",
        action=argparse.BooleanOptionalAction,
        help="skip the Ethernet or Wi-Fi requirement but still require NAS access",
    )
    parser.add_argument("--ssid", help="allowed Wi-Fi name")
    parser.add_argument(
        "--nas-probe-path",
        help="rclone path to check for read access (does not change backup destinations)",
    )
    parser.add_argument(
        "--mynas",
        help="path to the standalone mynas executable",
    )
    parser.add_argument(
        "--device-hours",
        type=positive_hours,
        help="hours between device backups",
    )
    parser.add_argument(
        "--cloud-hours",
        type=positive_hours,
        help="hours between cloud backups",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--dry-run",
        action="store_true",
        help="preview due sources offline without network or lock checks",
    )
    mode.add_argument("--run", action="store_true", help="back up due sources when all checks pass")
    args = parser.parse_args(argv)
    args.config = args.config.expanduser().absolute()
    try:
        settings = load_settings(args.config)
    except FileNotFoundError:
        parser.error(
            f"No scheduler config at {args.config}. Copy config/dist.schedules.env there "
            "and edit it, or select a file with --config."
        )
    for key, value in settings.items():
        name = key.lower()
        if getattr(args, name) is not None:
            continue
        if key == "STATIONARY":
            value = value.lower() == "true"
        elif key in ("DEVICE_HOURS", "CLOUD_HOURS"):
            try:
                value = positive_hours(value)
            except (ValueError, argparse.ArgumentTypeError) as error:
                parser.error(f"{args.config}: {key} must be a positive whole number ({error})")
        elif key == "MYNAS" and value == "auto":
            value = find_binary(Path(__file__).resolve())
        setattr(args, name, value)
    return args


def main():
    state = Path(os.environ.get("XDG_STATE_HOME", ""))
    if not state.is_absolute():
        state = Path.home() / ".local/state"
    try:
        return check_once(parse_args(), state / "mynas")
    except KeyboardInterrupt:
        notify("interrupted")
        return 130
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        notify("error")
        print(error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
