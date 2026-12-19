# mynas — spec v0.1

Backup tool around rclone. One shared library, thin entry points per device.

## Sources

- 5 machines: this Mac, 2 NUCs, 1 laptop, 1 Home Assistant box
- 2 cloud accounts (pull only)
- 4 phones, of which 2 hold data worth backing up (open, see tracker)

Each machine backs up its whole user home directory.

## Owners

More than one owner exists. Each device belongs to an owner.

The owner decides which NAS home the data lands in.

## Destination

- LAN NAS only, no cloud writes
- Root: `<NAS_HOME_PREFIX>/<NAS_ACCOUNT>/backups/device-<DEVICE_MACHINE>`
- `current/` — live mirror of the home directory
- `versions/<stamp>/` — files changed or deleted in that run

The home directory is the tree root, so `~/Documents/x` is `current/Documents/x`.

## Excludes

One exclude file per OS on the device, e.g. `~/.config/mynas/backup-exclude-macos.txt`,
next to the config file and passed to rclone as `--exclude-from`. Copy it there
manually from the repo's `config/<os>/backup-exclude.txt`. Patterns are relative to
the home directory.

## Prune

Runs after every backup.

A folder under `versions/` is removed when older than `NAS_PRUNE_AGE`, or when more
than `NAS_PRUNE_COUNT` remain (oldest go first).

Empty version folders are removed.

## Commands

- `mynas check` — validate the config and check that the exclude file exists.
  Missing or empty optional settings from `config/dist.mynas.conf` produce a
  warning. Template values are examples and are never applied automatically.
- `mynas backup [--dry-run]` — sync home to `current/`, changed files to `versions/<stamp>/`
- `mynas backup list` — list version stamps
- `mynas backup search <path>` — path is relative to home, or absolute; show `current`
  and every stamp that holds it
- `--config <path>` — config file, defaults to the location below

## Config

Per device: `~/.config/mynas/mynas.conf`

Keys are uppercase:

- `DEVICE_OWNER` — the person
- `DEVICE_MACHINE` — this machine
- `NAS_ACCOUNT` — the account used on the NAS
- `NAS_HOME_PREFIX` — the folder holding the accounts' homes
- `NAS_PRUNE_COUNT` (optional) — keep at most this many version folders
- `NAS_PRUNE_AGE` (optional) — drop version folders older than this, e.g. `3yr`
- `LOG_ENABLED` (optional) — `true` or `false`. File logging defaults to off.
- `LOG_VERBOSITY` (optional) — `0` (normal, the default), `1` (`-v`) or `2` (`-vv`).
  An explicit command-line verbosity overrides this setting even when file
  logging is off.

## Backup logs

When enabled, backup, list and search append their outcome and rclone diagnostics
to the user log. Verbose output can include file names. `mynas check` shows the
log path. Neither `check` nor `backup --dry-run` writes to the log. Sync excludes
the active log automatically when it is inside the source folder.

- macOS uses `~/Library/Logs/mynas/mynas.log`.
- Linux uses `$XDG_STATE_HOME/mynas/mynas.log`, normally `~/.local/state/mynas/mynas.log`.
- Windows uses `%LOCALAPPDATA%\mynas\Logs\mynas.log`.

## Reach

A device is "in reach" when the NAS name resolves and answers.

A configured tunnel also counts as in reach.

## Triggers

Per device, configurable:

- `start` — run on reach
- `ask` — prompt if the device is configured that way
- `scheduled` — run when possible, only while in reach

## Verify

rclone's own verification decides pass or fail. Errors surface, never swallowed.

Note: the NAS exposes no md5/sha1, so rclone compares size and time.

## Restore

Manual, through the WebDAV interface. mynas is write-only.

## Shared library

One Python package holds all logic.

Each device gets a thin entry point only.

Later possible: Rust or mobile wrappers, same rules.

## Out of scope for v0.1

- phones
- restore tooling

## v0.1 scope

This Mac only. Linux boxes come next.
