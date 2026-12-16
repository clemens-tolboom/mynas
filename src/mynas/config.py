"""Read the per-device mynas.conf."""

from dataclasses import dataclass
from pathlib import Path

DEFAULT_PATH = Path.home() / ".config" / "mynas" / "mynas.conf"

KEYS = ("DEVICE_OWNER", "DEVICE_MACHINE", "NAS_ACCOUNT", "NAS_HOME_PREFIX")


@dataclass(frozen=True)
class Config:
    device_owner: str
    device_machine: str
    nas_account: str
    nas_home_prefix: str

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


def load(path: Path = DEFAULT_PATH) -> Config:
    """Load and validate the config file."""
    values = parse(path.read_text())
    missing = [key for key in KEYS if not values.get(key)]
    if missing:
        raise ValueError(f"missing keys in {path}: {', '.join(missing)}")
    return Config(
        device_owner=values["DEVICE_OWNER"],
        device_machine=values["DEVICE_MACHINE"],
        nas_account=values["NAS_ACCOUNT"],
        nas_home_prefix=values["NAS_HOME_PREFIX"],
    )
