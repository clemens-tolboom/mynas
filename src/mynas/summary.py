"""Backup timings shared by live syncs and read-only log summaries."""

import os
import re
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import TextIO

from mynas.config import SOURCE_ID
from mynas.runlog import record


def now() -> datetime:
    return datetime.now().astimezone().replace(microsecond=0)


def timing(start: datetime, stop: datetime | None) -> str:
    if stop is None:
        return f"{start:%H:%M:%S}  --:--:--  --:--:--"
    seconds = int((stop - start).total_seconds())
    hours, remainder = divmod(seconds, 3600)
    minutes, seconds = divmod(remainder, 60)
    return f"{start:%H:%M:%S}  {stop:%H:%M:%S}  {hours:02}:{minutes:02}:{seconds:02}"


@dataclass
class Row:
    name: str
    start: datetime
    stop: datetime | None = None
    status: str = "INCOMPLETE"


@dataclass
class Session:
    id: str
    start: datetime
    stop: datetime | None = None
    rows: list[Row] = field(default_factory=list)
    inferred: bool = False

    @classmethod
    def begin(cls, log: TextIO | None):
        start = now()
        session = cls(f"{start:%Y%m%d-%H%M%S}-{os.getpid()}", start)
        session.event(log, start, "begin")
        return session

    def event(self, log: TextIO | None, at: datetime, message: str) -> None:
        record(log, f"session {self.id} {message}", at)

    def update(self, at: datetime, name: str, status: str) -> None:
        if status == "started":
            self.rows.append(Row(name, at))
        elif self.rows and self.rows[-1].name == name and self.rows[-1].stop is None:
            row = self.rows[-1]
            row.stop = at
            row.status = "OK" if status == "finished" else "FAILED"

    def render(self, brief: bool = False) -> str:
        ok = sum(r.status == "OK" for r in self.rows)
        failed = sum(r.status == "FAILED" for r in self.rows)
        incomplete = self.stop is None or ok + failed != len(self.rows)
        note = " (estimated grouping)" if self.inferred else ""
        counts = f"{ok} succeeded, {failed} failed"
        if incomplete:
            counts += ", session incomplete"
        total = timing(self.start, self.stop)
        if brief:
            return f"{self.id:<23}  {total}  {counts}{note}"
        width = max([6, *(len(row.name) for row in self.rows)])
        return "\n".join(
            [
                f"Backup summary — {self.start:%Y-%m-%d}  {self.id}{note}",
                "",
                f"{'Source':<{width}}  Start     Stop      Duration  Status",
                *(f"{r.name:<{width}}  {timing(r.start, r.stop)}  {r.status}" for r in self.rows),
                "",
                f"{'Total':<{width}}  {total}",
                counts,
            ]
        )


def history(path: Path) -> list[Session]:
    sessions = []
    active = {}
    legacy = None
    with path.open("rb") as stream:
        for raw in stream:
            # Skip rclone diagnostics without decoding the entire log.
            if not raw.startswith((b" session ", b" backup sync "), 25):
                continue
            try:
                at = datetime.fromisoformat(raw[:25].decode("ascii"))
            except ValueError:
                continue
            message = raw[26:].decode(errors="replace").strip()
            session = None
            if message.startswith("session "):
                legacy = None
                key, _, message = message[8:].partition(" ")
                if not re.fullmatch(r"[a-zA-Z0-9_-]+", key):
                    continue
                if message == "begin":
                    active[key] = Session(key, at)
                    sessions.append(active[key])
                    continue
                session = active.get(key)
                if session is None:
                    continue
                if message == "end":
                    session.stop = at
                    del active[key]
                    continue

            match = re.match(
                r"backup sync (started|finished \(exit=0\)|failed) for ([^ :]+)", message
            )
            if not match or not SOURCE_ID.fullmatch(match[2]):
                continue
            status, name = match[1].split()[0], match[2]
            if session is None:
                # Earlier logs have no IDs. Only join consecutive, distinct sources.
                if status == "started":
                    if (
                        legacy is None
                        or legacy.stop is None
                        or not 0 <= (at - legacy.stop).total_seconds() <= 1
                        or any(r.name == name for r in legacy.rows)
                    ):
                        legacy = Session(
                            f"{at:%Y%m%d-%H%M%S}-{len(sessions) + 1}", at, inferred=True
                        )
                        sessions.append(legacy)
                    legacy.stop = None
                if legacy is None or (status != "started" and legacy.rows[-1].name != name):
                    continue
                session = legacy
                if status != "started":
                    session.stop = at
            session.update(at, name, status)
    return sessions


def summarize(path: Path, args) -> str:
    if args.date is not None:
        if not re.fullmatch(r"[0-9]{8}", args.date):
            raise ValueError("use --date YYYYMMDD")
        try:
            datetime.strptime(args.date, "%Y%m%d")
        except ValueError:
            raise ValueError("use --date YYYYMMDD") from None
    try:
        sessions = history(path)
    except FileNotFoundError:
        sessions = []
    if args.session is not None:
        sessions = [s for s in sessions if s.id == args.session]
        if not sessions:
            raise ValueError("unknown session ID")
    elif args.date:
        sessions = [s for s in sessions if s.start.strftime("%Y%m%d") == args.date]
    elif not args.all and not args.list:
        sessions = sessions[-1:]
    if not sessions:
        return "No backup sessions found."
    if args.list:
        return "\n".join(
            [
                f"{'Session':<23}  Start     Stop      Duration  Result",
                *(s.render(brief=True) for s in sessions),
            ]
        )
    return "\n\n".join(s.render() for s in sessions)
