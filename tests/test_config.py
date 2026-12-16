"""tests for mynas.config."""

from pathlib import Path

import pytest

from mynas import config

SAMPLE = """
# comment

DEVICE_OWNER=clemens
DEVICE_MACHINE=mac-mini
NAS_ACCOUNT=clemens
NAS_HOME_PREFIX=homes
"""


def test_load_sample(tmp_path: Path):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE)
    cfg = config.load(path)
    assert cfg.device_machine == "mac-mini"
    assert cfg.backup_path() == "homes/clemens/backups/device-mac-mini"


def test_missing_key():
    values = config.parse("DEVICE_OWNER=clemens\n")
    assert "DEVICE_MACHINE" not in values


def test_bad_key_case():
    with pytest.raises(ValueError, match="upper case"):
        config.parse("device_owner=clemens\n")
