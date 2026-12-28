"""Shared settings and the ordered list of sources allowed on this machine."""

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

# Wheels bundle the template next to this module. Editable installs use the checkout.
TEMPLATE_PATH = Path(__file__).with_name("dist.mynas.conf")
if not TEMPLATE_PATH.is_file():
    TEMPLATE_PATH = Path(__file__).resolve().parents[2] / "config" / "dist.mynas.conf"

REQUIRED = ("NAS_HOME_PREFIX", "SOURCES")
SOURCE_ID = re.compile(r"(device|cloud)/[a-z0-9][a-z0-9-]*")

AGE_UNITS = {"d": 1, "w": 7, "mo": 30, "yr": 365}


@dataclass(frozen=True)
class Config:
    directory: Path
    sources: tuple[str, ...]
    nas_home_prefix: str
    nas_prune_count: int | None = None
    nas_prune_age_days: int | None = None
    log_enabled: bool = False
    log_verbosity: int = 0


def parse(text: str) -> dict[str, str]:
    """Parse settings, folding indented SOURCES entries into the single-line form."""
    values: dict[str, str] = {}
    in_sources = False
    source_lines = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if in_sources and "=" not in line:
            if not raw.startswith((" ", "\t")) or "," in line:
                raise ValueError("SOURCES expects one indented ID per line without commas")
            source_lines.append(line)
            continue
        if "=" not in line:
            raise ValueError(f"not KEY=VALUE: {raw!r}")
        key, value = line.split("=", 1)
        key = key.strip()
        if key != key.upper() or not key:
            raise ValueError(f"key must be upper case: {key!r}")
        if key in values:
            raise ValueError(f"duplicate key: {key}")
        values[key] = value.strip()
        in_sources = key == "SOURCES" and not values[key]
    if source_lines:
        values["SOURCES"] = ",".join(source_lines)
    return values


def require(values: dict[str, str], keys: tuple[str, ...], path: Path) -> None:
    missing = [key for key in keys if not values.get(key)]
    if missing:
        raise ValueError(f"missing keys in {path}: {', '.join(missing)}")


def parse_sources(text: str) -> tuple[str, ...]:
    names = tuple(item.strip() for item in text.split(","))
    for name in names:
        if not SOURCE_ID.fullmatch(name):
            raise ValueError(f"invalid SOURCES entry {name!r}, expected device/name or cloud/name")
    if len(set(names)) != len(names):
        raise ValueError("duplicate entry in SOURCES")
    return names


def parse_age(text: str) -> int:
    """Parse an age like 10d, 4w, 6mo, 3yr into days."""
    match = re.fullmatch(r"(\d+)(d|w|mo|yr)", text.strip())
    if not match:
        raise ValueError(f"bad age: {text!r} (use e.g. 10d, 4w, 6mo, 3yr)")
    number, unit = int(match.group(1)), match.group(2)
    return number * AGE_UNITS[unit]


def load(path: Path = DEFAULT_PATH) -> Config:
    """Load and validate the config file."""
    return from_values(parse(path.read_text()), path)


def missing_optional_settings(values: dict[str, str]) -> list[str]:
    """List unset optional keys in template order, ignoring the example values."""
    template = parse(TEMPLATE_PATH.read_text())
    return [key for key in template if key not in REQUIRED and not values.get(key)]


def from_values(values: dict[str, str], path: Path) -> Config:
    """Validate parsed settings and build the runtime config."""
    require(values, REQUIRED, path)
    prefix = values["NAS_HOME_PREFIX"]
    if ":" in prefix or "\\" in prefix or ".." in prefix.split("/"):
        raise ValueError("invalid NAS_HOME_PREFIX")

    count_raw = values.get("NAS_PRUNE_COUNT")
    if count_raw and not count_raw.isdecimal():
        raise ValueError("NAS_PRUNE_COUNT must be a non-negative integer")
    age_raw = values.get("NAS_PRUNE_AGE")
    enabled = (values.get("LOG_ENABLED") or "false").lower()
    if enabled not in ("true", "false"):
        raise ValueError("LOG_ENABLED must be true or false")
    verbosity = values.get("LOG_VERBOSITY") or "0"
    if verbosity not in ("0", "1", "2"):
        raise ValueError("LOG_VERBOSITY must be 0, 1 or 2")
    return Config(
        directory=path.parent,
        sources=parse_sources(values["SOURCES"]),
        nas_home_prefix=prefix,
        nas_prune_count=int(count_raw) if count_raw else None,
        nas_prune_age_days=parse_age(age_raw) if age_raw else None,
        log_enabled=enabled == "true",
        log_verbosity=int(verbosity),
    )
