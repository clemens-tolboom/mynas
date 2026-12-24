"""Build the pinned static C library and matching header for the host."""

import json
import os
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
VERSION = (ROOT / "crates/mynas-core/librclone.version").read_text().strip()
MODULE = "github.com/rclone/rclone"
HOOK = ROOT / "crates/mynas-core/librclone/logging.go"


def main() -> None:
    host = subprocess.check_output(["go", "env", "GOOS", "GOARCH"], text=True).splitlines()
    build = ROOT / "scratch/rust" / VERSION / "-".join(host)
    build.mkdir(parents=True, exist_ok=True)
    archive = build / "librclone.a"
    built_hook = build / HOOK.name
    # Keep temporary source paths and per-build IDs out of the release binary.
    flags = ["-trimpath", "-ldflags", f"-s -w -buildid= -X {MODULE}/fs.Version={VERSION}"]
    signature = json.dumps([subprocess.check_output(["go", "version"], text=True).strip(), *flags])
    built_flags = build / "flags.json"
    if (
        archive.is_file()
        and archive.with_suffix(".h").is_file()
        and built_hook.is_file()
        and built_hook.read_bytes() == HOOK.read_bytes()
        and built_flags.is_file()
        and built_flags.read_text() == signature
    ):
        return

    source = json.loads(
        subprocess.check_output(["go", "mod", "download", "-json", f"{MODULE}@{VERSION}"])
    )
    # Conda's Go defaults to target-prefixed compilers. Use the host toolchain.
    env = {"CC": "cc", "CXX": "c++", **os.environ, "CGO_ENABLED": "1"}
    # Named Go files must share a directory. Leave the Go module cache untouched.
    module = Path(source["Dir"])
    with TemporaryDirectory(dir=build) as tmp:
        entry = shutil.copyfile(module / "librclone/librclone.go", Path(tmp) / "librclone.go")
        hook = shutil.copyfile(HOOK, Path(tmp) / HOOK.name)
        output = Path(tmp) / archive.name
        subprocess.run(
            [
                "go",
                "build",
                "-mod=readonly",
                "-buildmode=c-archive",
                *flags,
                "-o",
                output,
                entry,
                hook,
            ],
            cwd=module,
            env=env,
            check=True,
        )
        output.replace(archive)
        output.with_suffix(".h").replace(archive.with_suffix(".h"))
        hook.replace(built_hook)
        built_flags.write_text(signature)


if __name__ == "__main__":
    main()
