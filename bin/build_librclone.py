"""Build the pinned static C library and matching header for the host."""

import json
import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = (ROOT / "crates/mynas-core/librclone.version").read_text().strip()
MODULE = "github.com/rclone/rclone"


def main() -> None:
    host = subprocess.check_output(["go", "env", "GOOS", "GOARCH"], text=True).splitlines()
    build = ROOT / "scratch/rust" / VERSION / "-".join(host)
    build.mkdir(parents=True, exist_ok=True)
    archive = build / "librclone.a"
    if archive.is_file() and archive.with_suffix(".h").is_file():
        return

    source = json.loads(
        subprocess.check_output(["go", "mod", "download", "-json", f"{MODULE}@{VERSION}"])
    )
    # Conda's Go defaults to target-prefixed compilers. Use the host toolchain.
    env = {"CC": "cc", "CXX": "c++", **os.environ, "CGO_ENABLED": "1"}
    subprocess.run(
        [
            "go",
            "build",
            "-mod=readonly",
            "-buildmode=c-archive",
            "-ldflags",
            f"-s -w -X {MODULE}/fs.Version={VERSION}",
            "-o",
            archive,
            "./librclone",
        ],
        cwd=source["Dir"],
        env=env,
        check=True,
    )


if __name__ == "__main__":
    main()
