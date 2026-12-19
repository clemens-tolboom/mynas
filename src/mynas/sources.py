"""Resolve an explicitly listed source and its NAS destination."""

import re
from dataclasses import dataclass
from pathlib import Path

from mynas.config import Config, parse, require


@dataclass(frozen=True)
class Source:
    config: Config
    name: str
    owner: str
    nas_account: str
    nas_remote: str
    origin: Path | str  # Local directory or named rclone remote.
    excludes: Path

    @property
    def destination(self) -> str:
        prefix = self.config.nas_home_prefix.rstrip("/")
        return f"{self.nas_remote}{prefix}/{self.nas_account}/backups/{self.name}"

    def check_inputs(self) -> None:
        """Check sync inputs locally without contacting either remote."""
        if isinstance(self.origin, Path) and not self.origin.is_dir():
            raise ValueError(f"not a directory: {self.origin}")
        if not self.excludes.is_file():
            raise FileNotFoundError(f"exclude file missing: {self.excludes}")
        with self.excludes.open("rb"):
            pass


def _remote(values: dict[str, str], key: str) -> str:
    remote = values[key]
    if not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*:", remote):
        raise ValueError(f"{key} must name an rclone remote ending in ':'")
    return remote


def load_source(config: Config, name: str) -> Source:
    if name not in config.sources:
        raise ValueError(f"{name!r} is not listed in SOURCES")

    folder = config.directory / name
    path, excludes = folder / "config.conf", folder / "excludes.txt"
    # Read older installations as a pair without mixing the two naming schemes.
    if not path.exists() and not excludes.exists() and (folder / "config").is_file():
        path, excludes = folder / "config", folder / "excludes"
    values = parse(path.read_text())
    local = name.startswith("device/")
    keys = ("OWNER", "NAS_ACCOUNT", "NAS_REMOTE", "SOURCE_PATH" if local else "SOURCE_REMOTE")
    require(values, keys, path)
    unknown = values.keys() - set(keys)
    if unknown:
        raise ValueError(f"unexpected keys in {path}: {', '.join(sorted(unknown))}")

    account = values["NAS_ACCOUNT"]
    if not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", account):
        raise ValueError("NAS_ACCOUNT must be a single account name")
    nas_remote = _remote(values, "NAS_REMOTE")
    if local:
        try:
            origin = Path(values["SOURCE_PATH"]).expanduser()
        except RuntimeError as err:
            raise ValueError(f"invalid SOURCE_PATH: {err}") from err
        if not origin.is_absolute():
            raise ValueError("SOURCE_PATH must be absolute or start with ~")
    else:
        origin = _remote(values, "SOURCE_REMOTE")
        if origin == nas_remote:
            raise ValueError("SOURCE_REMOTE and NAS_REMOTE must be different")

    return Source(config, name, values["OWNER"], account, nas_remote, origin, excludes)
