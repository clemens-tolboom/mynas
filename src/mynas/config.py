"""Read the per-device mynas.conf."""

import os
import re
import sys
from dataclasses import dataclass
from pathlib import Path


def config_dir() -> Path:
    """Default config folder: ~/.config/mynas, or %APPDATA%/mynas on Windows."""
    if sys.platform == "win32":
        base = os.environ.get("APPDATA")
        root = Path(base) if base else Path.home() / "AppData" / "Roaming"
    else:
        base = os.environ.get("XDG_CONFIG_HOME")
        root = Path(base) if base else Path.home() / ".config"
    return root / "mynas"


DEFAULT_PATH = config_dir() / "mynas.conf"

REQUIRED = ("DEVICE_OWNER", "DEVICE_MACHINE", "NAS_ACCOUNT", "NAS_HOME_PREFIX")

AGE_UNITS = {"d": 1, "w": 7, "mo": 30, "yr": 365}


@dataclass(frozen=True)
class Config:
    device_owner: str
    device_machine: str
    nas_account: str
    nas_home_prefix: str
    nas_prune_count: int | None = None
    nas_prune_age_days: int | None = None

    def backup_path(self) -> str:
        """Remote path on the NAS for this machine."""
        return f"{self.nas_home_prefix}/{self.nas_account}/backups/device-{self.device_machine}"


def parse(text: str) -> dict[str, str]:
    """Parse KEY=VALUE lines, skipping blanks and comments."""
    values: dict[str, str] = {}
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            raise ValueError(f"not KEY=VALUE: {raw!r}")
        key, value = line.split("=", 1)
        key = key.strip()
        if key != key.upper() or not key:
            raise ValueError(f"key must be upper case: {key!r}")
        values[key] = value.strip()
    return values


def parse_age(text: str) -> int:
    """Parse an age like 10d, 4w, 6mo, 3yr into days."""
    match = re.fullmatch(r"(\d+)(d|w|mo|yr)", text.strip())
    if not match:
        raise ValueError(f"bad age: {text!r} (use e.g. 10d, 4w, 6mo, 3yr)")
    number, unit = int(match.group(1)), match.group(2)
    return number * AGE_UNITS[unit]


def load(path: Path = DEFAULT_PATH) -> Config:
    """Load and validate the config file."""
    values = parse(path.read_text())
    missing = [key for key in REQUIRED if not values.get(key)]
    if missing:
        raise ValueError(f"missing keys in {path}: {', '.join(missing)}")

    count_raw = values.get("NAS_PRUNE_COUNT")
    age_raw = values.get("NAS_PRUNE_AGE")
    return Config(
        device_owner=values["DEVICE_OWNER"],
        device_machine=values["DEVICE_MACHINE"],
        nas_account=values["NAS_ACCOUNT"],
        nas_home_prefix=values["NAS_HOME_PREFIX"],
        nas_prune_count=int(count_raw) if count_raw else None,
        nas_prune_age_days=parse_age(age_raw) if age_raw else None,
    )
