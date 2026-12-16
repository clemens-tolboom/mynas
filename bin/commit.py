#!/usr/bin/env python3
"""Commit exactly the files listed in scratch/files.json.

scratch/files.json is either:
  ["path/a", "path/b"]
or
  {"files": ["path/a"], "message": "optional message"}

A message given on the command line overrides the one in the file.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "scratch" / "files.json"


def load_spec() -> tuple[list[str], str | None]:
    raw = json.loads(SPEC.read_text())
    if isinstance(raw, list):
        return raw, None
    return raw["files"], raw.get("message")


def main() -> int:
    files, message = load_spec()
    if len(sys.argv) > 1:
        message = " ".join(sys.argv[1:])
    if not message:
        sys.exit("no commit message in scratch/files.json or argv")

    for name in files:
        path = (ROOT / name).resolve()
        if not path.is_relative_to(ROOT) or not path.exists():
            sys.exit(f"not a file in the repo: {name}")

    subprocess.run(["git", "add", "--", *files], cwd=ROOT, check=True)
    subprocess.run(["git", "commit", "-m", message, "--", *files], cwd=ROOT, check=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
