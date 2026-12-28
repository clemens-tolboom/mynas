"""tests for mynas.config."""

from pathlib import Path

import pytest

from mynas import config

SAMPLE = """
# comment

SOURCES=device/mac-mini, cloud/gdrive-alice
NAS_HOME_PREFIX=homes
"""


def test_load_sample(tmp_path: Path):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE)
    cfg = config.load(path)
    assert cfg.directory == tmp_path
    assert cfg.sources == ("device/mac-mini", "cloud/gdrive-alice")
    assert cfg.nas_home_prefix == "homes"
    assert cfg.log_enabled is False
    assert cfg.log_verbosity == 0


def test_logging_template():
    cfg = config.load(config.TEMPLATE_PATH)
    assert cfg.log_enabled is True
    assert cfg.log_verbosity == 1


def test_multiline_sources_match_single_line(tmp_path):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE)
    original = config.load(path)
    path.write_text(
        "SOURCES=  \n    device/mac-mini\n\n    # cloud/paused\n"
        "\tcloud/gdrive-alice\nNAS_HOME_PREFIX=homes\n"
    )
    assert config.load(path) == original


@pytest.mark.parametrize("setting", ["LOG_ENABLED=maybe", "LOG_VERBOSITY=-1", "LOG_VERBOSITY=3"])
def test_invalid_logging_setting(tmp_path: Path, setting: str):
    path = tmp_path / "mynas.conf"
    path.write_text(SAMPLE + setting)
    with pytest.raises(ValueError, match=setting.split("=")[0]):
        config.load(path)


def test_missing_sources(tmp_path):
    with pytest.raises(ValueError, match="SOURCES"):
        config.from_values({"NAS_HOME_PREFIX": "homes"}, tmp_path / "mynas.conf")


@pytest.mark.parametrize(
    "names",
    ["", "other/name", "device/../cloud", "cloud/..", "/dev", "cloud/x,", "device/a,device/a"],
)
def test_bad_sources(names):
    with pytest.raises(ValueError, match="SOURCES"):
        config.parse_sources(names)


def test_duplicate_setting():
    with pytest.raises(ValueError, match="duplicate key: SOURCES"):
        config.parse(SAMPLE + "SOURCES=device/b\n")


def test_bad_key_case():
    with pytest.raises(ValueError, match="upper case"):
        config.parse("sources=device/mac-mini\n")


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
