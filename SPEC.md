# mynas configuration and behavior

The `mynas` command backs up device folders and cloud accounts to a NAS.
It runs once per invocation. The optional [scheduler](#scheduler) decides
which sources are due. An operating system timer invokes it.

For setup, see [Your first backup](README.md#set-up-your-first-backup),
[Multiple devices and accounts](MULTI_DEVICE_CONFIG.md) and
[rclone connections](RCLONE.md). For the Rust implementation and builds,
see [RUST.md](RUST.md).

## Where files go

Each active source has a unique ID such as `device/mac-mini` or
`cloud/gdrive-carol`. Its backup root is
`<NAS_REMOTE><NAS_HOME>/backups/<source-id>/`.

| Directory | Contents |
| --- | --- |
| `current/` | Mirror of the source after the latest sync. A source deletion can remove the corresponding file here. |
| `versions/YYYYMMDD-HHMMSS/` | Previous copies of files replaced or deleted during that sync. Unchanged files stay in `current/`. |

A version folder contains changes from one run. To recover a file, search
both locations and [copy it out](README.md#recover-a-file). Keep independent
originals outside the mirror. See [TANK.md](TANK.md) for additive media storage.

## Main configuration

The CLI reads `~/.config/mynas/mynas.conf`. A nonempty `XDG_CONFIG_HOME`
replaces `~/.config`. An explicit `--config FILE` before the command takes
priority. The [Finder preview](macos/app/README.md#saved-configuration) remembers
its selection separately and passes it to the CLI with `--config`.

| Setting | Meaning when configured | If omitted |
| --- | --- | --- |
| `NAS_HOME` | Path each NAS login uses for its own folder, such as `home` | Required |
| `SOURCES` | Ordered list of active source IDs | Required |
| `NAS_PRUNE_COUNT` | Nonnegative integer limit on version folders per source | No count limit |
| `NAS_PRUNE_AGE` | Maximum age, such as `10d`, `4w`, `6mo` or `3yr` | No age limit |
| `LOG_ENABLED` | Append results and diagnostics to the user log | `false` |
| `LOG_VERBOSITY` | `0` NOTICE, `1` INFO or `2` DEBUG | `0` |

Use uppercase keys. Only `SOURCES` accepts multiple lines. Either separate
IDs with commas on one line or put one indented ID per line after an empty
`SOURCES=`. Blank lines and whole-line `#` comments are ignored.
The next setting ends the list. At least one ID is required.

IDs start with `device/` or `cloud/`. The name may contain lowercase ASCII
letters, digits and hyphens. It cannot start with a hyphen. IDs must be unique.

`mynas check` warns about missing or empty optional settings. It does not
apply values from the [example configuration](config/dist.mynas.conf).

## Source configuration

Each ID names a directory relative to the main configuration file.
It must contain `config.conf` and a readable `excludes.txt`, which may be empty.

| Setting in `config.conf` | Applies to | Meaning |
| --- | --- | --- |
| `OWNER` | All | Label shown by `check`. The NAS remote selects the login. |
| `NAS_REMOTE` | All | Destination rclone remote, such as `nas-bob:` |
| `SOURCE_PATH` | Device | Absolute local path, `~` or a path under `~/` |
| `SOURCE_REMOTE` | Cloud | Named rclone remote distinct from `NAS_REMOTE` |
| `EXCLUDE_TEMPLATE` | Device, optional | `macos`, `linux` or `windows` |

Both remote settings require a remote name ending in a colon. Keep
credentials in rclone. A device template adds
`templates/<os>/excludes.txt` under the main configuration directory.
mynas passes each selected file to rclone with `--exclude-from`.
Patterns are relative to the source root. An unreadable file fails validation.

## Commands

| Command | Behavior |
| --- | --- |
| `mynas list` or `mynas backup` | List active IDs in run order, then mark other complete sources as inactive. |
| `mynas check` | Validate active settings and exclusion files locally. Show the log path when enabled. |
| `mynas backup --all --dry-run` | Print planned sync commands without contacting remotes or predicting file changes. |
| `mynas backup --all` | Sync active sources sequentially and prune each successful sync. |
| `mynas backup list` | List version folders. |
| `mynas backup search PATH` | Search the mirror and version folders. Use `--` before a path starting with a dash. |
| `mynas summary` | Read the latest backup session from the local log without loading configuration or contacting remotes. |

Both `list` and `check` warn about incomplete source directories. Unlisted
sources do not fail validation. Syncs, version listings and searches require
a build with librclone.

For syncs and previews, use either `--all` or one or more `--source ID`
options. Version listings and searches default to all active sources and
also accept repeated `--source`. The CLI rejects duplicate or unlisted IDs
before processing any source. Selected sources run in `SOURCES` order.
A preview without a selection exits with status 2.

If a sync fails, mynas skips pruning for that source and continues with
later sources. The timing table includes failed sources. A failed backup
returns a nonzero exit status. Transfer verification depends on the remotes.

## Retention

After a successful sync, mynas considers only valid local timestamps in
`versions/`. It removes folders strictly older than the age limit and
the oldest folders exceeding the count limit. Both limits apply to the
original listing before empty timestamp folders are cleaned up.

Age units represent fixed periods of 1, 7, 30 and 365 days for `d`, `w`,
`mo` and `yr`. **A count of zero removes all timestamped versions** on
the next successful sync. Omit the setting to disable the count limit.

## Transfer lock

Manual and scheduled live backups must acquire the same exclusive
`transfer.lock` in the user's mynas state directory before transferring data.
Hold it across all selected sources and pruning, even with logging disabled.
A conflicting CLI transfer exits immediately with code 75. Read-only commands
and previews remain available. The OS releases the lock on exit or crash.
Keep the file in place. Separate machines or state directories do not share it.

**Future Tank requirement.** When [Tank ingest](TANK.md) is implemented,
its copy operation must acquire this same `transfer.lock` for the whole
transfer so it cannot overlap a backup or another Tank copy.

## Scheduler

[bin/mynas-schedule.py](bin/mynas-schedule.py) runs on Linux and macOS.
See [Schedule device and cloud backups](README.md#schedule-device-and-cloud-backups)
for invocation examples.

Both checkout and standalone invocations read all six settings from one file.
The default is `~/.config/mynas/schedules.env`, honoring `XDG_CONFIG_HOME`.
`--config FILE` selects a complete replacement. A missing or incomplete
file is an error. Explicit command-line options take priority.
[config/dist.schedules.env](config/dist.schedules.env) is a setup template.
Local `dev.schedules.env` and the offline fixture `test.schedules.env` require
explicit selection. The scheduler reports the selected path before checks.

| Setting | Distributed example | Purpose |
| --- | --- | --- |
| `STATIONARY` | `false` | With `false`, require Ethernet or matching Wi-Fi on the default route. With `true`, allow any network and still check NAS access. |
| `SSID` | `Home` | Exact Wi-Fi name. If the OS hides it, the Wi-Fi check fails. |
| `NAS_PROBE_PATH` | `nas-carol:home` | Folder the external `rclone lsd` command must be able to list. This checks read access only. Each source selects its own destination. |
| `MYNAS` | `auto` | Search PATH, beside the script, then the project's `dist/`. An explicit relative path such as `./dist/mynas` is relative to the settings file. |
| `DEVICE_HOURS` | `1` | Minimum whole hours between successful completion and the next device backup. |
| `CLOUD_HOURS` | `24` | Same interval for each cloud source. Both intervals must be positive. |

| Mode | What happens |
| --- | --- |
| No mode flag | Report checks and eligible commands. Probe the NAS even if the network check fails. |
| `--dry-run` | Preview due sources offline, skipping network, lock and NAS checks. |
| `--run` | Require an allowed network, an available scheduler lock, no active transfer, a due source and a successful NAS probe. |

The scheduler holds a separate `schedule.lock` while checking due times,
running the command and updating timers. If the CLI returns 75 after the
initial transfer check, the scheduler skips the run and leaves timers unchanged.
It uses one `mynas backup --json`
invocation with a repeated `--source ID` for each due source. A preview
uses the same selection with `--dry-run`. The scheduler validates the returned
source set before updating `scheduled-success-<kind>-<name>` modification
times from each successful source's stop time, even on a nonzero exit.
Failures and incomplete sources stay due. Missing or unreadable results,
manual backups and previews leave these times unchanged.

The scheduler stores these files under `~/.local/state/mynas/` or
`$XDG_STATE_HOME/mynas/` when set. A source without a timestamp uses
the older shared `scheduled-success` timestamp if present. Otherwise
it is due immediately.

## Logs and summaries

The CLI writes `~/.local/state/mynas/mynas.log` when logging is enabled.
An absolute `XDG_STATE_HOME` replaces `~/.local/state`. Syncs automatically
exclude the active log if it falls inside a source folder.

Results go to stdout and diagnostics to stderr. Explicit `-v` or `--verbose`
overrides `LOG_VERBOSITY`. One occurrence selects INFO and two or more
select DEBUG. Verbose output can include filenames.

With logging enabled, syncs, version listings and searches append outcomes
and rclone diagnostics. Only syncs create backup sessions. Local checks,
source listings and previews leave the backup log untouched.

At NOTICE or INFO with file logging enabled, stderr shows the first
duplicate source file and a total if more are skipped. The log retains
each path. DEBUG or disabled logging shows each path on stderr.
Same-name files can differ, so a successful sync can still skip content.

Use one of `--list`, `--session ID`, `--date YYYYMMDD` (local start date)
or `--all` with `mynas summary`. Sessions use logged IDs and recorded UTC
offsets. For older logs, a different source starting within one second of
the previous finish can belong to the same estimated session. Missing end
times remain unknown.

### Session JSON

`backup --json` with an explicit sync selection and `summary --json`
emit one session object. The latest summary is `null` for empty history.
`--session ID` selects one object. An unknown ID is an error.
`--all`, `--list` and `--date YYYYMMDD` return arrays of sessions.

A session contains `id`, `inferred` (estimated grouping), `sources` in
execution order, `start`, `stop` and `duration_seconds`. Each source has the
same timing fields plus `source` and `status` (`OK`, `FAILED` or `INCOMPLETE`).
Timestamps include the UTC offset. Missing stop times and durations are
`null`. A partial failure returns the session and a nonzero exit code.
