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
    assert cfg.log_enabled is False
    assert cfg.log_verbosity == 0


def test_logging_template():
    cfg = config.load(config.TEMPLATE_PATH)
    assert cfg.log_enabled is True
    assert cfg.log_verbosity == 1


@pytest.mark.parametrize("setting", ["LOG_ENABLED=maybe", "LOG_VERBOSITY=-1", "LOG_VERBOSITY=3"])
def test_invalid_logging_setting(tmp_path: Path, setting: str):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE + setting)
    with pytest.raises(ValueError, match=setting.split("=")[0]):
        config.load(path)


def test_missing_key():
    values = config.parse("DEVICE_OWNER=clemens\n")
    assert "DEVICE_MACHINE" not in values


def test_bad_key_case():
    with pytest.raises(ValueError, match="upper case"):
        config.parse("device_owner=clemens\n")


def test_parse_age():
    assert config.parse_age("10d") == 10
    assert config.parse_age("4w") == 28
    assert config.parse_age("6mo") == 180
    assert config.parse_age("3yr") == 3 * 365


def test_parse_age_bad():
    with pytest.raises(ValueError, match="bad age"):
        config.parse_age("forever")


def test_load_prune_keys(tmp_path: Path):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE + "NAS_PRUNE_COUNT=50\nNAS_PRUNE_AGE=2yr\n")
    cfg = config.load(path)
    assert cfg.nas_prune_count == 50
    assert cfg.nas_prune_age_days == 2 * 365


def test_prune_keys_optional(tmp_path: Path):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE)
    cfg = config.load(path)
    assert cfg.nas_prune_count is None
    assert cfg.nas_prune_age_days is None


def test_config_dir_windows(monkeypatch, tmp_path):
    monkeypatch.setattr(config.sys, "platform", "win32")
    monkeypatch.setenv("APPDATA", str(tmp_path))
    assert config.config_dir() == tmp_path / "mynas"


def test_config_dir_xdg(monkeypatch, tmp_path):
    monkeypatch.setattr(config.sys, "platform", "darwin")
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    assert config.config_dir() == tmp_path / "mynas"


def test_config_dir_default(monkeypatch):
    monkeypatch.setattr(config.sys, "platform", "darwin")
    monkeypatch.delenv("XDG_CONFIG_HOME", raising=False)
    assert config.config_dir() == Path.home() / ".config" / "mynas"
