# mynas — spec v0.1

Backup tool around rclone. One shared library, thin entry points per device.

## Sources and owners

A machine runs an explicit, ordered list of device and cloud backups. Each
source has an owner, an rclone destination remote and an
exclude file. The same machine can pull several family members' cloud accounts.
Credentials stay in rclone.

See [Multi-device configuration](MULTI_DEVICE_CONFIG.md) for the file tree,
examples and migration from the earlier single-device layout.

## Destination

- Write to the LAN NAS only. Read cloud sources through rclone.
- Each source has its own root under
  `<NAS_REMOTE><NAS_HOME>/backups/<kind>/<name>`.
- `current/` mirrors the source root.
- `versions/<stamp>/` holds previous copies of changed or deleted files.

## Excludes

Every source requires its own `excludes.txt`. A device can also set
`EXCLUDE_TEMPLATE` to `macos`, `linux` or `windows` in its `config.conf`.
The shared file is `templates/<os>/excludes.txt` under the main config
directory. Cloud accounts use only their own file.

mynas passes each file to rclone with `--exclude-from`. Patterns are
relative to the source root and exclusions from both files apply.
The source fails validation if any selected file is missing or unreadable.

## Prune

Runs after each successful sync, before the next source starts.

A folder under `versions/` is removed when older than `NAS_PRUNE_AGE`, or when more
than `NAS_PRUNE_COUNT` remain (oldest go first).

Empty version folders are removed.

## Commands

- `mynas list` (and bare `mynas backup`) prints the IDs in `SOURCES` in run
  order under `Backups`. It appends `(inactive)` to other valid device and cloud
  IDs with both `config.conf` and `excludes.txt`.
  A valid folder containing files but missing either required file
  produces a `warning` naming the missing file. Discovery uses local files only.
- `mynas check` validates all listed configurations and excludes locally.
  It shows `.../excludes.txt` for each source and config-relative paths
  for shared templates. It marks inactive IDs with `warn` and reports
  incomplete folders as `list` does. Unlisted sources are skipped during
  validation and do not cause a failed check.
  Missing or empty optional settings from `config/dist.mynas.conf` produce a
  warning. Template values are examples and are never applied automatically.
- Bare `mynas backup` shows backup IDs like `mynas list`.
  Syncs and previews require either `--source <ID>` or `--all`.
  `--all` processes the listed sources
  sequentially. If a sync fails, mynas skips pruning for that source and
  continues with later sources. Any failure produces a non-zero exit status.
  `--dry-run` only prints the selected sync commands. Without a selection,
  it prints guidance to stderr and exits with status 2. `--all` and
  `--source` cannot be combined.
- `mynas backup list` lists version stamps.
- `mynas backup search <path>` searches the mirror and each version.
- A sync prints a timing table at every verbosity, including failed sources.
  Dry runs, version listings and searches do not create backup sessions.
- `mynas summary` shows the latest session from the local log without
  reading configuration or connecting to remotes. Choose one of `--list`,
  `--session ID`, `--date YYYYMMDD` (local start date) or `--all`.
- Repeat `--source <kind>/<name>` to select several active IDs for backup,
  dry run, version listing or search. Run them in `SOURCES` order.
  Reject duplicates and unlisted IDs before processing any source.
- `--config <path>` selects the main config before the command.

## Config

The default file is `~/.config/mynas/mynas.conf`. Keys are uppercase.

On macOS and Linux, the CLI honors `XDG_CONFIG_HOME` and an explicit
`--config` takes priority. The macOS [Finder preview](macos/README.md#finder-preview)
stores only a path in `~/Library/Application Support/mynas/preview.json`.
It defaults to `~/.config/mynas/mynas.conf` and passes the selected path to
the bundled CLI with `--config`. Neither CLI reads the app's pointer.

- `NAS_HOME` is the path each login uses for its own folder, e.g. `home`.
  The remote selects the login. `OWNER` is a label in the check report.
- `SOURCES` lists unique `device/name` and `cloud/name` IDs in run order.
  Use a comma-separated list on one line or put `SOURCES=` on its own
  followed by one indented ID per line without commas. Blank lines and
  whole-line `#` comments are ignored. The next setting ends the list.
  At least one active ID is required. Only `SOURCES` accepts multiple lines.
- `NAS_PRUNE_COUNT` (optional) limits the number of version folders per source.
- `NAS_PRUNE_AGE` (optional) limits version age, e.g. `3yr`.
- `LOG_ENABLED` (optional) accepts `true` or `false`. File logging defaults to off.
- `LOG_VERBOSITY` (optional) accepts `0` (NOTICE, the default), `1` (INFO) or
  `2` (DEBUG). Explicit flags override this setting. Count each `-v` or
  `--verbose` across the command and cap the total at two. `-vv`, `-v -v`
  and `-vvvv` all request DEBUG.

The directory for each listed source contains `config.conf` and `excludes.txt`.
Each `config.conf` sets `OWNER`, `NAS_REMOTE` and either
`SOURCE_PATH` for a device or `SOURCE_REMOTE` for a cloud account.

## Backup logs

Both CLIs apply the same level to rclone on all backends. Diagnostics go to
stderr and results to stdout. When enabled, `backup`, `backup list` and
`backup search` append their outcome and rclone diagnostics to the user log.
Verbose output can include file names. An absent history directory and a
search miss are expected outcomes. Other listing failures must surface.
Each logged sync writes a session ID on its begin, end and source status
lines. For older logs, group a distinct source with the preceding session
when it starts within one second of the previous finish. Label this estimate
and leave missing end times unknown. Durations use the recorded UTC offsets.
`mynas check` shows the log path. The local commands `list`, `check`,
bare `backup` and all dry runs leave the log untouched. Sync excludes
the active log automatically when it is inside the source folder.

- macOS and Linux use `$XDG_STATE_HOME/mynas/mynas.log`. If the variable
  is unset, empty or relative, both use `~/.local/state/mynas/mynas.log`.
- Windows uses `%LOCALAPPDATA%\mynas\Logs\mynas.log`.

With file logging enabled at NOTICE or INFO, each sync shows the first
duplicate source file on stderr and reports the total if more are skipped.
The log keeps every path. With `-vv` or file logging disabled, stderr also
shows every path. Duplicate directory notices, destination notices and
errors always remain visible. Same-name files can have different contents,
so a successful sync can still leave some entries without a backup.

## Verify

rclone verifies transfers. The available checks depend on the configured remotes.

## Restore

Restore files manually from the NAS.

## Shared library

The Rust crate `mynas-core` handles configuration, backup plans, transfers,
retention and history. The `mynas-cli` crate provides the `mynas` command.
The standalone executable embeds librclone.

## Out of scope for v0.1

- Scheduling and automatic activation
- NUCs and phones
- Restore tooling
