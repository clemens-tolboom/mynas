"""Build the Apple silicon CLI archive and Finder app."""

import gzip
import hashlib
import os
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

from build_librclone import ROOT, VERSION
from notices import write_notices

DIST = ROOT / "dist"
APP = ROOT / "macos/app"
AGENT = "local.mynas.schedule.plist"
AGENT_SOURCE = ROOT / "macos/cli" / f"{AGENT}.in"
TEMPLATES = [
    f"config/templates/{os_name}/excludes.txt" for os_name in ("macos", "linux", "windows")
]
EXAMPLE = "config/dist.mynas.conf"


def version(crate: str) -> str:
    return tomllib.loads((ROOT / "crates" / crate / "Cargo.toml").read_text())["package"]["version"]


CLI = version("mynas-cli")
CORE = version("mynas-core")
NAME = f"mynas-{CLI}-macos-arm64"


def build(folder: Path) -> None:
    flags = f"--remap-path-prefix={Path.home()}=/build"
    target = folder.parent / "target"
    subprocess.run(
        ["cargo", "build", "--release", "--frozen", "-p", "mynas-cli", "--features", "librclone"],
        check=True,
        env={**os.environ, "RUSTFLAGS": flags, "CARGO_TARGET_DIR": str(target)},
    )
    folder.mkdir()
    binary = folder / "mynas"
    shutil.copyfile(target / "release/mynas", binary)
    binary.chmod(0o755)
    (folder / "release.json").write_bytes(subprocess.check_output([binary, "manifest"]))
    write_notices(binary, folder / "LICENSES")
    for item in [EXAMPLE, *TEMPLATES]:
        (folder / item).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / item, folder / item)
    shutil.copyfile(AGENT_SOURCE, folder / AGENT)
    notes = (ROOT / "macos/cli/README.md").read_text()
    (folder / "README.md").write_text(
        f"{notes}\nmynas-cli {CLI} · mynas-core {CORE} · librclone {VERSION}\n"
    )


def archive(folder: Path, path: Path) -> None:
    # Normalize gzip and tar metadata, including the builder's uid and username.
    with gzip.GzipFile(path, "wb", compresslevel=6, mtime=0) as stream:
        with tarfile.open(fileobj=stream, mode="w") as tar:
            for file in sorted(folder.rglob("*")):
                if file.is_file():
                    info = tarfile.TarInfo(str(file.relative_to(folder.parent)))
                    info.size = file.stat().st_size
                    info.mode = 0o755 if file.name == "mynas" else 0o644
                    with file.open("rb") as source:
                        tar.addfile(info, source)


def sample(home: Path) -> None:
    source = home / "cloud/photos"
    source.mkdir(parents=True)
    (home / "mynas.conf").write_text(
        "NAS_HOME=home\nSOURCES=cloud/photos\nNAS_PRUNE_COUNT=10\n"
        "NAS_PRUNE_AGE=1yr\nLOG_ENABLED=false\nLOG_VERBOSITY=0\n"
    )
    (source / "config.conf").write_text("OWNER=Example\nNAS_REMOTE=nas:\nSOURCE_REMOTE=photos:\n")
    (source / "excludes.txt").write_text("*.tmp\n")


def verify_agent(path: Path, home: Path) -> None:
    if path.read_bytes() != AGENT_SOURCE.read_bytes():
        raise ValueError(f"Incorrect LaunchAgent in {path}")
    job = plistlib.loads(path.read_bytes())
    if job.keys() != {"Label", "ProgramArguments"} or job["Label"] + ".plist" != AGENT:
        raise ValueError("Expected an on-demand LaunchAgent")
    # Exercise the actual arguments with a stub CLI in an isolated home.
    cli = home / ".local/bin/mynas"
    cli.parent.mkdir(parents=True)
    cli.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\necho diagnostic >&2\nexit 2\n')
    cli.chmod(0o755)
    result = subprocess.run(job["ProgramArguments"], cwd="/", env={"HOME": str(home)})
    logs = home / "Library/Logs/mynas"
    if (
        result.returncode != 2
        or (logs / "schedule.out.log").read_text() != "schedule\n"
        or (logs / "schedule.err.log").read_text() != "diagnostic\n"
    ):
        raise ValueError("LaunchAgent must preserve check arguments, logs and exit status")


def verify(path: Path) -> None:
    expected = {
        "mynas",
        "release.json",
        "README.md",
        "LICENSES/Go.txt",
        "LICENSES/Rust.txt",
        "LICENSES/Rust-library.html",
        AGENT,
        EXAMPLE,
        *TEMPLATES,
    }
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        with tarfile.open(path) as tar:
            if sorted(tar.getnames()) != sorted(f"{NAME}/{file}" for file in expected):
                raise ValueError(f"Unexpected archive contents {tar.getnames()}")
            if not all(member.isfile() for member in tar):
                raise ValueError("Only regular files are allowed")
            tar.extractall(root, filter="data")
        verify_agent(root / NAME / AGENT, root / "agent home & test")
        binary = root / NAME / "mynas"
        if not os.access(binary, os.X_OK):
            raise ValueError("Missing executable bit")
        home = root / "test home"
        settings = home / ".config/mynas"
        sample(settings)
        work = root / "outside"
        work.mkdir()
        (home / "rclone.conf").write_text(f"[nas]\ntype = alias\nremote = {home}/nas\n")
        target = home / "nas/home/backups/cloud/photos/versions"
        target.mkdir(parents=True)
        env = {"HOME": str(home), "PATH": "", "RCLONE_CONFIG": str(home / "rclone.conf")}

        def run(*args: str) -> str:
            return subprocess.check_output([binary, *args], cwd=work, env=env, text=True)

        config = ["--config", str(settings / "mynas.conf")]
        if run("manifest") != (binary.parent / "release.json").read_text():
            raise ValueError("Release manifest mismatch")
        if run("--version") != f"mynas-cli {CLI}\nmynas-core {CORE}\nlibrclone pin {VERSION}\n":
            raise ValueError("Version mismatch")
        pointer = home / "Library/Application Support/mynas/preview.json"
        pointer.parent.mkdir(parents=True)
        pointer.write_text('{"configPath":"~/other/mynas.conf"}')
        checked = run("check")
        pointer.unlink()
        if "ok      cloud/photos" not in checked or run("check") != checked:
            raise ValueError("CLI defaults must be independent of the Finder preview")
        if run(*config, "check") != checked:
            raise ValueError("Sample configuration failed")
        if "rclone sync photos: nas:home/backups/cloud/photos/current" not in run(
            *config, "backup", "--dry-run", "--all"
        ):
            raise ValueError("Unexpected backup plan")
        if run(*config, "backup", "list", "--source", "cloud/photos") != "no versions\n":
            raise ValueError("Embedded librclone failed to list the local alias")
        if any(target.iterdir()) or (target.parent / "current").exists():
            raise ValueError("Preview changed the test backup")


def app_bundle(folder: Path, app: Path) -> None:
    contents = app / "Contents"
    mac = contents / "MacOS"
    resources = contents / "Resources"
    mac.mkdir(parents=True)
    resources.mkdir()
    sample(resources / "Example")
    for item in ("LICENSES", "config"):
        shutil.copytree(folder / item, resources / item)
    shutil.copyfile(APP / "README.md", resources / "README.md")
    shutil.copyfile(folder / "release.json", resources / "release.json")
    shutil.copyfile(folder / AGENT, resources / AGENT)
    shutil.copytree(APP / "Commands", resources / "Commands")
    shutil.copytree(ROOT / "macos/hammerspoon/MyNas.spoon", resources / "MyNas.spoon")
    shutil.copy(folder / "mynas", mac / "mynas")
    plist = {
        "CFBundleExecutable": "MynasPreview",
        "CFBundleName": "mynas",
        "CFBundleIdentifier": "local.mynas.preview",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": CLI,
        "CFBundleVersion": CLI,
        "CFBundleIconFile": "Mynas.icns",
        "LSMinimumSystemVersion": "13.0",
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    cache = ["-module-cache-path", ROOT / "scratch/swift-cache"]
    swift = [
        "swiftc",
        *cache,
        "-target",
        "arm64-apple-macosx13.0",
        "-parse-as-library",
        APP / "ConfigPointer.swift",
        APP / "Installation.swift",
        APP / "CLI.swift",
    ]
    for name in ("ConfigPointerTests", "InstallationTests", "CLITests"):
        tests = app.parent / name
        subprocess.run([*swift, APP / f"{name}.swift", "-o", tests], check=True)
        subprocess.run([tests, mac / "mynas"], check=True)
    icons = app.parent / "Mynas.iconset"
    icons.mkdir()
    subprocess.run(["swift", *cache, APP / "Icon.swift", icons], check=True)
    subprocess.run(["iconutil", "-c", "icns", icons, "-o", resources / "Mynas.icns"], check=True)
    subprocess.run(
        [*swift, "-O", APP / "Mynas.swift", "-o", mac / "MynasPreview"],
        check=True,
    )
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)


def main() -> None:
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        raise SystemExit("Build on Apple silicon macOS")
    DIST.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=DIST) as tmp:
        folder = Path(tmp) / NAME
        path = Path(tmp) / f"{NAME}.tar.gz"
        build(folder)
        archive(folder, path)
        verify(path)
        app = Path(tmp) / "mynas.app"
        app_bundle(folder, app)
        verify_agent(app / "Contents/Resources" / AGENT, Path(tmp) / "app home")
        previous = DIST / app.name
        if previous.exists():
            if not (previous / "Contents/MacOS/MynasPreview").is_file():
                raise FileExistsError(previous)
            previous.rename(Path(tmp) / "previous.app")
        try:
            app.rename(previous)
        except OSError:
            if (Path(tmp) / "previous.app").exists():
                (Path(tmp) / "previous.app").rename(previous)
            raise
        (folder / AGENT).replace(DIST / AGENT)
        path.replace(DIST / path.name)
        with (DIST / path.name).open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        checksum = f"{digest}  {path.name}\n"
        (DIST / f"{path.name}.sha256").write_text(checksum)
        print(checksum, end="")
        print(previous)


if __name__ == "__main__":
    main()
