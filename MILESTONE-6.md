# Milestone 6 — Test a desktop release

**Proposal for review** · [Rust migration plan](RUST.md#migration-order)

Install the full Rust CLI on a desktop and run it from any directory.
The build machine needs the [toolchain](RUST.md#build-librclone). The target machine
should need neither a checkout nor Git, Pixi, Python, Rust or Go.

**Start with 6a on Apple silicon.** We can inspect and test an archive
without changing anyone's installation. The [Pixi switch](MILESTONE-7.md)
only affects commands run through Pixi in the checkout.

## 6a — Build a versioned archive

Build the optimized CLI with the `librclone` feature and locked dependencies.
Use the [CLI version](crates/mynas-cli/Cargo.toml) in the archive name.
Record the core version and librclone pin separately in the release notes.

Run `pixi run package-macos` from the repository root on Apple silicon.
The task uses the [Mac toolchain](RUST.md#set-up-a-new-machine), the Rust standard
library notices from rust-docs and cached Cargo dependencies. It builds
the CLI in a clean Cargo directory and writes the outputs to `dist/`.

The archive is `mynas-0.1.14-macos-arm64.tar.gz` with this layout.

```text
mynas-0.1.14-macos-arm64/
├── mynas
├── README.md
├── LICENSES/
└── config/
    ├── dist.mynas.conf
    └── templates/
        ├── linux/excludes.txt
        ├── macos/excludes.txt
        └── windows/excludes.txt
```

The executable embeds librclone, the Go runtime and the validation template.
The example config is there for people setting up their first backup.
Include dependency notices and document any system libraries or external
helpers required by the tested backends.

- [x] Build twice from the same revision and compare archive contents.
- [x] Verify the executable bit and inspect the file list for stray configs,
      credentials, logs and build files.
- [x] Unpack into a temporary directory. Run `--version`, `check` and a dry
      run from a different directory with a disposable home.

On 2026-12-24, two builds on macOS 15.7.4 arm64 produced byte-identical
archives, including after rebuilding librclone. Both used mynas-cli 0.1.10,
mynas-core 0.1.10 and librclone v1.76.1. The unpacked CLI also listed
versions through a local alias with an empty PATH. The archive has nine
files and the CLI matches the executable inside the app. The SHA-256
checksum is in the adjacent `.tar.gz.sha256` file.

### Finder preview

Open `dist/mynas.app` on macOS 13 or later. The [preview's path setting](macos/README.md#finder-preview)
points to `~/.config/mynas/mynas.conf` by default. Use **Choose config…**
to remember a different file for the app, or **Use example** for a
temporary demo. **Check settings** validates local inputs and
**Backup plan** prints the dry run. Neither view starts a sync.
The app has a local ad-hoc signature and has not been notarized.

## 6b — Install per user and preserve local settings

The proposed macOS and Linux layout keeps the installation under `~/.local/`.

```text
~/.local/
├── bin/mynas -> ../share/mynas/0.1.14/mynas
└── share/mynas/0.1.14/
    ├── mynas
    ├── README.md
    ├── LICENSES/
    └── config/
```

Test this layout in a temporary home first. If an existing `mynas` command
belongs to another installation, report the conflict and leave it in place.
A versioned binary can be tested directly before activating the link.

- [ ] Keep existing `mynas.conf`, `device/`, `cloud/` and rclone credentials
      untouched. Respect custom config locations.
- [ ] Copy missing OS templates into the selected mynas config directory.
      Report differences and leave locally edited files intact.
- [ ] Check that an existing [multi-source setup](MULTI_DEVICE_CONFIG.md)
      works unchanged and a fresh installation enables no backups by itself.

**For review** — Is a report during installation enough, or would a future
`mynas templates check` command be useful for comparing local edits?

## 6c — Upgrade and roll back

Install the next release beside the previous one. Verify the new binary
before switching the link. Keep the previous directory available so an
upgrade can be reversed by pointing the link back.

- [ ] Test an upgrade, an interrupted installation and a rollback.
- [ ] Compare settings, edited templates and credentials before and after.
      Confirm that switching versions alone leaves backup history untouched.
- [ ] Verify both releases can read the same test configuration and history.
      Document any incompatibility before offering an upgrade.

Rolling back the executable cannot recover files already pruned.

## 6d — Verify each desktop target

The optimized Mac binary has run outside the checkout on the build machine.
A fresh installation on a clean machine is still pending. Build the Linux
archive on Linux with its own native library.

| Check | Apple silicon macOS | x86-64 Linux |
| --- | --- | --- |
| Local sync, exclusions, logging, search and pruning | Passed in isolation | Pending |
| Optimized executable outside the checkout | Passed on build machine | Pending |
| Fresh install without development tools | Pending | Pending |
| Upgrade, interrupted install and rollback | Pending | Pending |

Use disposable local remotes for transfers. Replace and delete test files,
verify the saved bytes, then force a failed sync and confirm its history
survives. Record the OS, versions and results for each archive.

Windows support needs its own build and tests for paths, logs and installation.
Shipping the Windows exclusion template makes no claim of executable support.

## 6e — Automate the release checks

Two proposed Pixi tasks would run on the build machine.

| Task | Expected result |
| --- | --- |
| `pixi run release` | Build the host archive under `dist/` and generate SHA-256 checksums |
| `pixi run check-release` | Verify checksums, unpack and exercise the packaged CLI in isolation |

Collect the platform archives and their checksums into one release.
CI and publication can follow once the local process works.

**Ready for review** when each proposed target has a tested archive,
documented dependencies and a demonstrated rollback. Record outstanding
platform gaps before deciding where to switch the default.
