"""List local backup configurations and resolve enabled sources."""

import re
from dataclasses import dataclass
from pathlib import Path

from mynas.config import SOURCE_ID, Config, parse, require


@dataclass(frozen=True)
class Source:
    config: Config
    name: str
    owner: str
    nas_account: str
    nas_remote: str
    origin: Path | str  # Local directory or named rclone remote.
    excludes: Path
    template_excludes: Path | None = None

    @property
    def exclude_files(self) -> tuple[Path, ...]:
        if self.template_excludes is None:
            return (self.excludes,)
        return (self.template_excludes, self.excludes)

    @property
    def destination(self) -> str:
        prefix = self.config.nas_home_prefix.rstrip("/")
        return f"{self.nas_remote}{prefix}/{self.nas_account}/backups/{self.name}"

    def check_inputs(self) -> None:
        """Check sync inputs locally without contacting either remote."""
        if isinstance(self.origin, Path) and not self.origin.is_dir():
            raise ValueError(f"not a directory: {self.origin}")
        for path in self.exclude_files:
            if not path.is_file():
                raise FileNotFoundError(f"exclude file missing: {path}")
            with path.open("rb"):
                pass


def _remote(values: dict[str, str], key: str) -> str:
    remote = values[key]
    if not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*:", remote):
        raise ValueError(f"{key} must name an rclone remote ending in ':'")
    return remote


def _source_files(folder: Path) -> tuple[Path, Path]:
    path, excludes = folder / "config.conf", folder / "excludes.txt"
    # Read older installations as a pair without mixing the two naming schemes.
    if not path.exists() and not excludes.exists() and (folder / "config").is_file():
        return folder / "config", folder / "excludes"
    return path, excludes


def _source_folders(config: Config):
    """Yield unlisted folders with valid source IDs, in display order."""
    for kind in ("device", "cloud"):
        root = config.directory / kind
        if not root.is_dir():
            continue
        for folder in sorted(root.iterdir()):
            name = f"{kind}/{folder.name}"
            if name in config.sources or not SOURCE_ID.fullmatch(name) or not folder.is_dir():
                continue
            yield name, folder


def inactive_sources(config: Config) -> list[str]:
    """Find unlisted file pairs for display only, without reading their contents."""
    inactive = []
    for name, folder in _source_folders(config):
        if all(path.is_file() for path in _source_files(folder)):
            inactive.append(name)
    return inactive


def incomplete_sources(config: Config) -> list[tuple[str, list[str]]]:
    """Find unlisted source folders with files but missing the required pair."""
    incomplete = []
    for name, folder in _source_folders(config):
        files = [entry for entry in folder.iterdir() if not entry.name.startswith(".")]
        if not files:
            continue
        missing = [path.name for path in _source_files(folder) if not path.is_file()]
        if missing:
            incomplete.append((name, missing))
    return incomplete


def load_source(config: Config, name: str) -> Source:
    if name not in config.sources:
        raise ValueError(f"{name!r} is not listed in SOURCES")

    path, excludes = _source_files(config.directory / name)
    values = parse(path.read_text())
    local = name.startswith("device/")
    keys = ("OWNER", "NAS_ACCOUNT", "NAS_REMOTE", "SOURCE_PATH" if local else "SOURCE_REMOTE")
    require(values, keys, path)
    optional = {"EXCLUDE_TEMPLATE"} if local else set()
    unknown = values.keys() - set(keys) - optional
    if unknown:
        raise ValueError(f"unexpected keys in {path}: {', '.join(sorted(unknown))}")

    template_excludes = None
    if "EXCLUDE_TEMPLATE" in values:
        template = values["EXCLUDE_TEMPLATE"]
        if template not in ("macos", "linux", "windows"):
            raise ValueError("EXCLUDE_TEMPLATE must be macos, linux or windows")
        template_excludes = config.directory / "templates" / template / "excludes.txt"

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

    return Source(
        config=config,
        name=name,
        owner=values["OWNER"],
        nas_account=account,
        nas_remote=nas_remote,
        origin=origin,
        excludes=excludes,
        template_excludes=template_excludes,
    )
