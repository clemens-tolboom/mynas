"""Collect dependency notices from the local caches used for the macOS binary."""

import json
import re
import shutil
import subprocess
from pathlib import Path

from build_librclone import MODULE, VERSION


def output(*args: str | Path) -> str:
    return subprocess.check_output(args, text=True).strip()


def licenses(directory: Path, label: str) -> str:
    texts = []
    for path in sorted(directory.iterdir()):
        if path.is_file() and path.name.lower().startswith(
            ("license", "licence", "copyright", "copying", "notice", "unlicense", "patents")
        ):
            texts.append(f"\n--- {label} / {path.name} ---\n\n{path.read_text()}\n")
    if not texts:
        raise ValueError(f"No notices for {label}")
    return "".join(texts)


def write_notices(binary: Path, dest: Path) -> None:
    dest.mkdir()
    info = output("go", "version", "-m", binary).splitlines()
    go = Path(output("go", "env", "GOROOT"))
    cache = Path(output("go", "env", "GOMODCACHE"))
    runtime = (go / "VERSION").read_text().splitlines()[0]
    if not info[0].endswith(runtime) or f"\tdep\t{MODULE}\t(devel)\t" not in info:
        raise ValueError("Rebuild librclone with the active Go toolchain")
    with (dest / "Go.txt").open("w") as notices:
        notices.write(licenses(go, runtime))
        for line in info:
            if line.startswith("\t=>"):
                raise ValueError(f"Unexpected Go module replacement {line}")
            if line.startswith("\tdep\t"):
                _, name, version, *_ = line.split()
                if name == MODULE:
                    version = VERSION
                label = f"{name}@{version}"
                # Go escapes uppercase letters on case-insensitive file systems.
                folder = re.sub("[A-Z]", lambda m: "!" + m[0].lower(), label)
                notices.write(licenses(cache / folder, label))

    docs = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    shutil.copyfile(docs / "COPYRIGHT-library.html", dest / "Rust-library.html")
    metadata = json.loads(
        output(
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--frozen",
            "--features",
            "librclone",
            "--filter-platform",
            "aarch64-apple-darwin",
        )
    )
    with (dest / "Rust.txt").open("w") as notices:
        notices.write(output("rustc", "--version") + "\n")
        for package in metadata["packages"]:
            if package["source"]:
                label = f"{package['name']} {package['version']}"
                notices.write(licenses(Path(package["manifest_path"]).parent, label))
