# Backing up devices and family cloud accounts

One machine can back up its own files and several cloud accounts. Each source
has its own NAS login, destination and exclude rules. The machine running the
backup can change without moving a cloud account's history.

## What runs

`mynas backup --all` runs only the entries in `SOURCES`, in the order listed.
Adding a directory alone never enables a backup. Remove an entry from the list
to disable it while keeping its settings and history.

Use `mynas list` or `mynas backup` to find IDs for `--source`. Active IDs
appear in run order. A device or cloud folder with both configuration files and no
entry in `SOURCES` appears at the end with `(inactive)`. You can enable
it by adding its ID to `SOURCES`.

The Mac mini example has three sources. The first two share Clemens's NAS
account. The third uses Alice's own login and NAS home.

| Source | Reads from | Writes to |
| --- | --- | --- |
| `device/mac-mini` | `~` | `nas-clemens:homes/clemens/backups/device/mac-mini/` |
| `cloud/gdrive-clemens` | `gdrive-clemens:` | `nas-clemens:homes/clemens/backups/cloud/gdrive-clemens/` |
| `cloud/gdrive-alice` | `gdrive-alice:` | `nas-alice:homes/alice/backups/cloud/gdrive-alice/` |

For each source, mynas waits for the sync to finish. On success it prunes that
source's history before starting the next source. A failed sync skips pruning.
If any source fails, mynas continues with the remaining entries, lists the
failures at the end and exits with a non-zero status.

Runs are manual. There is no scheduling or automatic activation. Run a given
cloud backup on only one machine at a time. Separate invocations do not
coordinate with each other.

## Local files

The default configuration lives under `~/.config/mynas/`. The directory
containing the selected `mynas.conf` is the base for all source lookups.

```text
~/.config/mynas/
├── mynas.conf
├── templates/
│   ├── macos/
│   │   └── excludes.txt
│   ├── linux/
│   │   └── excludes.txt
│   └── windows/
│       └── excludes.txt
├── device/
│   └── mac-mini/
│       ├── config.conf
│       └── excludes.txt
└── cloud/
    ├── gdrive-clemens/
    │   ├── config.conf
    │   └── excludes.txt
    └── gdrive-alice/
        ├── config.conf
        └── excludes.txt
```

Every source requires both `config.conf` and `excludes.txt`.

### Shared settings in `mynas.conf`

```ini
NAS_HOME_PREFIX=homes
NAS_PRUNE_COUNT=1000
NAS_PRUNE_AGE=3yr
LOG_ENABLED=true
LOG_VERBOSITY=1

SOURCES=
    device/mac-mini
    cloud/gdrive-clemens
    cloud/gdrive-alice
```

Indent one ID per line without commas. To pause a backup, put `#` before
its ID. Keep at least one ID active. Existing single-line lists still work.

Keep `NAS_HOME_PREFIX=homes` for the existing layout. mynas passes that
prefix to rclone without adding a leading slash. Check how each NAS remote
resolves the path before the first sync.

Each entry must be unique and have the form `device/name` or `cloud/name`.
Use lowercase letters, digits and hyphens for the name. The name becomes
part of the NAS path, so renaming it selects a different history.

### Local files in `device/mac-mini/config.conf`

```ini
OWNER=clemens
NAS_ACCOUNT=clemens
NAS_REMOTE=nas-clemens:
SOURCE_PATH=~
EXCLUDE_TEMPLATE=macos
```

`SOURCE_PATH` selects an absolute directory or a path starting with `~`.
For example, `~/Documents/notes.txt` lands in
`device/mac-mini/current/Documents/notes.txt`.

### A family member's account in `cloud/gdrive-alice/config.conf`

```ini
OWNER=alice
NAS_ACCOUNT=alice
NAS_REMOTE=nas-alice:
SOURCE_REMOTE=gdrive-alice:
```

- `OWNER` identifies the person in the check report.
- `NAS_ACCOUNT` names the folder under `homes`.
- `NAS_REMOTE` selects the rclone login for the destination.
- `SOURCE_REMOTE` selects the cloud account to read.

See [rclone in a nutshell](RCLONE.md) to set up and check each login. Use the
trailing colon on each remote name. Verify that each NAS login belongs to the
intended family member. mynas cannot infer the login from a folder name.

### Shared and device-specific exclusions

Every source has an `excludes.txt` beside its `config.conf`. Devices can also
select one shared file with `EXCLUDE_TEMPLATE`. The available templates are
[macos](config/templates/macos/excludes.txt),
[linux](config/templates/linux/excludes.txt) and
[windows](config/templates/windows/excludes.txt).

For example, the Mac mini uses both of these files.

| File | What belongs here |
| --- | --- |
| `templates/macos/excludes.txt` | Common rules such as macOS caches and logs |
| `device/mac-mini/excludes.txt` | Choices for this Mac such as `/Nextcloud/**` and `/Nextcloud2/**` |

Each line is an rclone pattern relative to the source root. A match in
either file excludes the item. Device rules can add exclusions but cannot
undo a shared rule. Leave the device file empty if the template is enough.

For four Linux machines, set `EXCLUDE_TEMPLATE=linux` in each device's
`config.conf`. Maintain the common rules in one file and distribute that
file to `templates/linux/excludes.txt` beside each installation's
`mynas.conf`. Each machine keeps its own additions. mynas reads the files
on each run and does not distribute updates between machines.

Omit `EXCLUDE_TEMPLATE` to keep using a standalone device file. Cloud sources
always use their own exclusions. `mynas check` lists the files in use.
A missing or unreadable file blocks the affected source.

## NAS history

Each source has its own mirror and dated versions. The NAS layout for the
example is shown below.

```text
homes/
├── clemens/backups/
│   ├── device/mac-mini/
│   │   ├── current/
│   │   └── versions/<stamp>/
│   └── cloud/gdrive-clemens/
│       ├── current/
│       └── versions/<stamp>/
└── alice/backups/
    └── cloud/gdrive-alice/
        ├── current/
        └── versions/<stamp>/
```

The previous Mac layout was `homes/clemens/backups/device-mac-mini/`.
The new layout uses `homes/clemens/backups/device/mac-mini/`. mynas does
not move, delete or import the old tree. To retain that history, plan any
move of `current/` and `versions/` separately before the first new sync.

## Preview the repository examples

These two commands read the templates without installing them, writing logs
or running rclone.

```sh
pixi run mynas --config config/dist.mynas.conf check
pixi run mynas --config config/dist.mynas.conf backup --all --dry-run
```

`check` validates the local files, source names, paths and remote syntax.
It prints the derived destinations. It does not test credentials, remote
availability or NAS permissions. The dry run prints the sync commands only.

## Moving from the old configuration

1. Use [dist.mynas.conf](config/dist.mynas.conf) as the model for
   `mynas.conf`. Keep your prefix, retention and logging settings.
2. Create a directory for each desired source as shown in [config](config/).
   Move the owner and NAS account settings into its `config.conf` and choose the
   corresponding rclone remote. The directory name replaces `DEVICE_MACHINE`.
3. If using the Mac example, install both `templates/macos/excludes.txt` and
   `device/mac-mini/excludes.txt`. Keep any personal rules in the device
   file. Review the cloud exclusions separately.
4. List only the sources this machine should run. An old config without
   `SOURCES` fails validation. There is no automatic conversion.
5. Check the configuration and preview the paths before syncing. The
   `--source` option now selects a listed name. Set local paths in
   `SOURCE_PATH` instead of passing a directory on the command line.

## Commands with the installed configuration

```sh
mynas list
mynas backup
mynas check
mynas backup --all --dry-run
mynas backup --source cloud/gdrive-alice --dry-run
mynas backup list --source device/mac-mini
mynas backup search Documents/notes.txt
```

To retry two sources, preview the selection first. Omit `--dry-run` to sync.

```sh
mynas backup --dry-run --source cloud/gdrive-clemens --source cloud/gdrive-alice
```

Repeat `--source` for each ID. The same selection works with `backup list`
and `backup search`. The order in `SOURCES` determines the run order.
Duplicate or inactive IDs stop the command before any transfer.

Use `mynas backup --all` for the full sequence or
`mynas backup --source device/mac-mini` for one listed source. These commands
update the NAS. Sync can replace or remove files from `current/`, storing the
previous copies in `versions/<stamp>/`.

List and search label results by source when several are selected. Use
source-relative search paths across accounts. To search an absolute local
path, select its device with `--source`.
