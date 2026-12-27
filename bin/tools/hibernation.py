#!/usr/bin/env python2
"""Read a Synology DSM hibernation history once, after the overnight test.

On the NAS, from the directory containing this file:
    python2 -B hibernation.py
    python2 -B hibernation.py --date 2026-12-27
    python2 -B hibernation.py --log-dir /path/to/copied/logs

Uses only the Python 2.7 standard library. Also works on Python 3.
No monitoring, network requests, configuration changes or report files.
Reading logs can wake the disks. Note your login time before connecting.
"""

import argparse
import gzip
import os
import re
import sys
import zlib
from collections import deque
from datetime import datetime, timedelta


ISO = re.compile(r"^(\d{4}-\d\d-\d\d[T ]\d\d:\d\d:\d\d)")
SLEEP = re.compile(r"hibernate from \[([^\]]+)\]", re.I)
WAKE = re.compile(r"wake up from deep\s*sleep", re.I)
JOB = re.compile(r"running job:\s*([a-zA-Z0-9_.-]+)")
# Some debug logs use human-readable dmesg dates, others use uptime.
DMESG = re.compile(r"^\[\w+\s+(\w+\s+\d+\s+[\d:]+\s+\d{4})\]")
UPTIME = re.compile(r"\[\s*(\d+\.\d+)\]")
PROCESS = re.compile(r"\bpid:\s*(\d+)\s*\(([a-zA-Z0-9_.:/+-]+)\)", re.I)
IO = re.compile(r"\b(READ|WRITE|dirtied)\b", re.I)


def warn(message):
    sys.stderr.write("Note: %s\n" % message)


def lines(folder, name, available):
    """Stream the previous and current log, including gzip rotation."""
    for suffix in (".1.gz", ".1", ""):
        path = os.path.join(folder, name + suffix)
        if not os.path.isfile(path):
            continue
        try:
            opener = gzip.open if suffix.endswith(".gz") else open
            with opener(path, "rb") as stream:
                available.add(name)
                for raw in stream:
                    yield raw.decode("ascii", "replace")
        except (IOError, OSError, EOFError, zlib.error) as error:
            warn("Cannot read %s (%s)" % (path, error))


def timestamp(line):
    try:
        match = ISO.match(line)
        if match:
            return datetime.strptime(match.group(1).replace("T", " "), "%Y-%m-%d %H:%M:%S")
        match = DMESG.match(line)
        if match:
            return datetime.strptime(match.group(1), "%b %d %H:%M:%S %Y")
    except ValueError:
        return None


def history(records):
    events = set()
    for line in records:
        match = SLEEP.search(line)
        if not match:
            continue
        try:
            end = timestamp(line)
            if not end:
                raise ValueError()
            # DSM omits the year from the sleep timestamp.
            start = datetime.strptime("%d %s" % (end.year, match.group(1)),
                                      "%Y %b %d %H:%M:%S")
            if start > end:
                start = start.replace(year=end.year - 1)
            events.add((end, start))
        except ValueError:
            warn("Skipped an unrecognised sleep timestamp in scemd.log")
    return sorted(events)


def spinups(records, times):
    for line in records:
        if WAKE.search(line):
            when = timestamp(line)
            if when:
                uptime = UPTIME.search(line)
                if when not in times or uptime:
                    times[when] = uptime.group(1) if uptime else None


def debug_clues(records, times, clues):
    """Keep process names only, never raw paths or command lines."""
    recent = deque(maxlen=20)
    clock = dict((up, when) for when, up in times.items() if up)
    for line in records:
        if WAKE.search(line):
            when = timestamp(line)
            uptime = UPTIME.search(line)
            if not when and uptime:
                when = clock.get(uptime.group(1))
            if when:
                times.setdefault(when, None)
                clues.setdefault(when, set()).update(item for item in recent if item)
            recent.clear()
            continue
        proc = PROCESS.search(line)
        action = IO.search(line)
        item = None
        if proc and action:
            item = "%s (PID %s) %s" % (proc.group(2), proc.group(1), action.group(1))
        recent.append(item)


def report(events, times, jobs, clues):
    total = timedelta()
    print("DSM local time | sleep start -> reported wake | duration")
    for end, start in events:
        total += end - start
        print("\n%s -> %s | %s" % (start, end, end - start))
        # One physical wake can produce a separate line per disk.
        candidates = [t for t in times if start <= t <= end]
        first = min(candidates) if candidates else None
        if first:
            print("  First spin-up: %s" % first.time())
            for item in sorted(clues.get(first, ())):
                print("  I/O before spin-up: %s" % item)
        for when, name in sorted(jobs):
            if max(start, (first or end) - timedelta(minutes=2)) <= when <= end:
                print("  Nearby job: %s %s" % (when.time(), name))
    print("\n%d wake-ups. Total reported sleep: %s" % (len(events), total))
    print("Nearby jobs and I/O are clues only. A matching time cannot prove the cause.")


def main():
    parser = argparse.ArgumentParser(description="Review Synology disk wake-ups offline.")
    parser.add_argument("--log-dir", default="/var/log", help="DSM log directory")
    parser.add_argument("--date", help="show all wakes on YYYY-MM-DD (default: latest 10)")
    args = parser.parse_args()
    available = set()

    def read(name):
        return lines(args.log_dir, name, available)

    events = history(read("scemd.log"))
    if "scemd.log" not in available:
        parser.error("Cannot read scemd.log. Check the directory and log permissions.")
    if args.date:
        try:
            day = datetime.strptime(args.date, "%Y-%m-%d").date()
        except ValueError:
            parser.error("--date requires YYYY-MM-DD")
        events = [(end, start) for end, start in events if end.date() == day]
    else:
        events = events[-10:]
    if not events:
        print("No matching sleep intervals found in scemd.log or its previous rotation.")
        return

    times, clues, jobs = {}, {}, set()
    for name in ("kern.log", "disk.log", "messages"):
        spinups(read(name), times)
        if all(any(start <= t <= end for t in times) for end, start in events):
            break
    for line in read("synocrond-execute.log"):
        job = JOB.search(line)
        if job:
            when = timestamp(line)
            if when:
                jobs.add((when, job.group(1)))
    for name in ("hibernationFull.log", "hibernation.log"):
        debug_clues(read(name), times, clues)
    if "synocrond-execute.log" not in available:
        warn("No readable synocrond-execute.log for scheduled jobs.")
    if not available.intersection(("hibernationFull.log", "hibernation.log")):
        warn("No readable hibernation debug logs. Process clues unavailable.")
    if not times:
        warn("No timed spin-up records found. Using DSM wake times.")
    report(events, times, jobs, clues)


if __name__ == "__main__":
    main()
