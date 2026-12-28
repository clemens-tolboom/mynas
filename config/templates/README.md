# Backup exclusions

**Keep the files needed to restore your work. Rebuild what you can.**
That includes keeping source code, assets, lockfiles, local Git history
and settings you cannot recreate.

We have many devices and cloud accounts to back up, including Macs,
Linux and Windows machines, Android devices, Nextcloud, Google Drive
and OneDrive. **Prioritize getting each source backed up and verifying
a restore.** We can refine shared rules as we go.

For example, the Mac mini skips its local Nextcloud folders. Before
relying on that choice, verify that each corresponding cloud account
has its own working backup. See the [multi-device guide](../../MULTI_DEVICE_CONFIG.md).

## Set up a backup today

Use the [first backup guide](../../README.md#set-up-your-first-backup).

1. Give each source a `config.conf` and an `excludes.txt`. The latter can be empty.
2. For a device, optionally set `EXCLUDE_TEMPLATE=macos`, `linux` or `windows`
   in `config.conf`. Review the [macOS](macos/excludes.txt),
   [Linux](linux/excludes.txt) or [Windows](windows/excludes.txt) rules first.
3. Keep the chosen template at `templates/<os>/excludes.txt` relative to the
   directory containing the active `mynas.conf`. Editing the repository
   does not update installed copies.
4. Add the source ID to `SOURCES` in `mynas.conf`. Run `pixi run mynas check`
   to see which files are used. This check does not run a backup.

The [Mac mini example](../device/mac-mini/config.conf) uses the macOS
template and its [own exclusions](../device/mac-mini/excludes.txt).
mynas passes both files to rclone on each run. **A match in either file
skips the item.** A device cannot undo a shared exclusion. If a shared rule
would skip something you need, omit `EXCLUDE_TEMPLATE` and put the rules
you want in the device file. Cloud sources use only their own file.

## How to read a rule

A leading `/` means the root of the selected source. For the Mac mini,
`SOURCE_PATH=~`, so that root is the home directory.

| Pattern | Skips | Still eligible under this rule |
| --- | --- | --- |
| `/Nextcloud/**` | `~/Nextcloud/x` | `~/Documents/Nextcloud/x` |
| `Nextcloud/**` | Both paths above | `~/MyNextcloud/x` |
| `/.ssh/id_*` | `~/.ssh/id_ed25519` | `~/.ssh/podman-machine-default` |
| `.godot/**` | `game/.godot/imported/x` | `game/project.godot` |
| `*.tmp` | `project/test.tmp` | `project/test.txt` |

`*` stays within one name. `**` can cross directory boundaries.
See [rclone pattern syntax](https://rclone.org/filtering/#pattern-syntax).

## Which rules belong together?

An application can run on several systems and store files in a different
place on each. Document the application, the OS path and what would be
lost on restore. The examples below describe the current files.

| Scope | Example | What it skips |
| --- | --- | --- |
| macOS | `/Library/Caches/**` | User Library caches |
| Linux desktop | `/.local/share/Trash/**` | User trash, including recoverable items |
| Windows | `/AppData/Local/Temp/**` | Temporary files in the user profile |
| npm on macOS and Linux | `.npm/_cacache/**` on macOS, `/.npm/_cacache/**` on Linux | Download cache, with different matching depth |
| npm on Windows | `/AppData/Local/npm-cache/**` | User npm cache |
| Rust and Node.js | `target/**`, `node_modules/**` | Build output and dependencies, wherever those names occur |
| Godot | `.godot/**` | [Generated project data](https://docs.godotengine.org/en/stable/tutorials/best_practices/version_control_systems.html#files-to-exclude-from-vcs) |
| Codex | `/.codex/packages/**`, `/.codex/auth.json` | Downloaded packages and a credential file. Sessions remain eligible |
| Mac mini | `/Pictures/**`, `/Music/**`, `/Nextcloud2/**` | Personal choices for this device |

### Decisions worth revisiting on a new device

- The macOS template treats **every** `scratch/` and `dist/` directory as
  disposable. That is deliberate here. We found source scripts under both
  names, including tracked Godot scripts in an add-on's `dist/` directory.
  Keep work you need outside those folders or narrow the rules.
- Whole application folders can mix caches and personal data. For example,
  `/.gradle/**` also skips [settings and initialization scripts](https://docs.gradle.org/current/userguide/directory_layout.html).
  `/.android/**` also skips keys and [emulator state](https://developer.android.com/studio/run/emulator-commandline).
- Known credential patterns cannot cover every filename. Treat backups as
  sensitive even when those rules are enabled. See [backup security](../../README.md#security).

## Find exact duplicates

Run this read-only comparison from the repository root in Bash or Zsh.
It sorts the active patterns for comparison and leaves the files alone.

```sh
active_patterns() {
    awk 'NF && !/^[[:space:]]*[#;]/' "$1" | LC_ALL=C sort -u
}
LC_ALL=C comm -12 \
    <(active_patterns config/templates/macos/excludes.txt) \
    <(active_patterns config/device/mac-mini/excludes.txt)
```

- **Identical** — `/Nextcloud/**` occurs in both files. Keep the shared rule
  and remove the device copy if the device will continue using that template.
- **Different scope** — `/Nextcloud/**` and `Nextcloud/**` are distinct.
  Preserve leading slashes, case and wildcards when comparing.
- **Intentional overlap** — the Mac mini skips `/Library/**`. Other Macs
  may need the template's narrower `/Library/Caches/**`. Keep both rules.

## Possible future improvements

These are options for later. The current CLI supports one optional OS
template per device. It has no application selector.

1. **Keep the current layout.** Sort active rules, move explanations here
   and consider warnings for exact duplicates in `mynas check`.
2. **Share application rules.** A possible layout is `common/excludes.txt`,
   an OS template, optional `apps/rust.txt` or `apps/godot.txt`, and the
   device file. A proposed `EXCLUDE_APPS=rust,godot` could select these.
   This reduces repetition across OS templates but adds files to distribute.
   The [Borg macOS lists](https://github.com/SterlingHooten/borg-backup-exclusions-macos)
   separate core, application and programming rules.
   [Duplicati](https://docs.duplicati.com/security-and-secrets/filters-in-duplicati)
   groups rules by purpose.
3. **Check the project before excluding a folder.** [Asimov](https://github.com/AsimovMac/asimov#how-it-works)
   checks for a nearby project file, such as `Cargo.toml` beside `target/`.
   This would require a discovery step in mynas.
4. **Support opt-out markers.** rclone's [`--exclude-if-present`](https://rclone.org/filtering/#exclude-directory-based-on-a-file)
   could skip a folder containing `.nobackup` or `CACHEDIR.TAG`. It checks
   for the filename, so a misplaced marker could hide an entire directory.

### Should we reuse .gitignore?

[GitHub's templates](https://github.com/github/gitignore) and
[BleachBit's application lists](https://github.com/bleachbit/cleanerml)
are useful sources of candidate paths. [tmignore](https://github.com/samuelmeuli/tmignore)
shows how to use Git ignore files for Time Machine.

Review candidates against the restore goal. A local database or unpublished
configuration can be essential to a restore even if Git ignores it.
[Git](https://git-scm.com/docs/gitignore) also interprets patterns relative
to the ignore file and supports `!` exceptions. Copying those lines directly
into rclone's `--exclude-from` changes their meaning.
