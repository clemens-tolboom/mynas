"""Per-user backup logs, shared by the CLI and rclone."""

import os
import sys
from datetime import datetime
from pathlib import Path
from typing import TextIO


def log_path() -> Path:
    if sys.platform == "darwin":
        root = Path.home() / "Library" / "Logs"
    elif sys.platform == "win32":
        local = os.environ.get("LOCALAPPDATA")
        root = Path(local) if local else Path.home() / "AppData" / "Local"
        return root / "mynas" / "Logs" / "mynas.log"
    else:
        state = os.environ.get("XDG_STATE_HOME")
        root = Path(state) if state and Path(state).is_absolute() else Path.home() / ".local/state"
    return root / "mynas" / "mynas.log"


def open_log() -> TextIO:
    path = log_path()
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    return path.open("a", encoding="utf-8", buffering=1)


def record(log: TextIO | None, message: str) -> None:
    if log is not None:
        now = datetime.now().astimezone().isoformat(timespec="seconds")
        print(f"{now} {message}", file=log)
