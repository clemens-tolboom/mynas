"""Check the shared Rust retention cases against Python without invoking rclone."""

import json
from datetime import datetime
from pathlib import Path
from subprocess import CompletedProcess
from types import SimpleNamespace

import pytest

from mynas import backup

HISTORY = json.loads(Path(__file__).with_name("retention.json").read_text())


@pytest.mark.parametrize("case", HISTORY["cases"])
def test_deletion_plan(case, monkeypatch):
    cfg = SimpleNamespace(nas_prune_count=case.get("count"), nas_prune_age_days=case.get("days"))
    source = SimpleNamespace(config=cfg, destination="nas:test")
    purged = []

    def listing(args, verbosity, log):
        if args == ["--dirs-only", "nas:test/versions/"]:
            entries = "".join(f"{name}/\n" for name in HISTORY["directories"])
        else:
            entries = "" if args == [f"nas:test/versions/{HISTORY['empty']}"] else "file\n"
        return CompletedProcess(args, 0, stdout=entries)

    def capture(command, **kwargs):
        assert command[:2] == ["rclone", "purge"]
        purged.append(command[2])

    monkeypatch.setattr(backup, "_lsf", listing)
    monkeypatch.setattr(backup, "run", capture)
    assert backup.prune(source, datetime.fromisoformat(HISTORY["now"])) == case["removed"]
    assert sorted(purged) == [f"nas:test/versions/{name}" for name in case["removed"]]
