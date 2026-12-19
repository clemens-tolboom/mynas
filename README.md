# mynas

Back up a folder on your computer or a cloud account to network storage
(a NAS). mynas uses [rclone](https://rclone.org/) to copy files. It keeps
the latest copy in `current/` and saves older copies of changed or deleted
files in `versions/`.

**Just added Nextcloud?** [Test it in rclone's Explorer](RCLONE.md#test-your-nextcloud-connection).
You can check the folder names before setting up a backup.

**Quick links** · [How files reach the NAS](RCLONE.md#what-happens-later-during-a-backup) · [Everyday commands](#everyday-commands)
· [Watch a backup](#watch-a-backup) · [Recover a file](#recover-a-file)

## Try it without touching the NAS

Install [Pixi](https://pixi.sh/latest/installation/). The project supports
Apple silicon Macs and 64-bit x86 Linux. Open a terminal in the project
folder, where you see `pixi.toml`. Run the following commands there.

```sh
pixi run mynas --config config/dist.mynas.conf check
pixi run mynas --config config/dist.mynas.conf backup --dry-run
```

The first command checks the example settings and shows where each backup
would go. The second prints the rclone commands mynas would run. Neither
connects to the NAS or lists which files would change. **Don't paste the
printed commands back into your terminal.** They would start a real sync.

## Set up your first backup

This walkthrough backs up the contents of **Documents**. For a smaller
first run, set `SOURCE_PATH` below to an existing folder with a few test
files. We'll call the folder we're backing up the **source** and give it
the name `device/laptop-docs`.

### 1. Connect rclone to your NAS

Install [rclone](https://rclone.org/install/). A **remote** is a saved
connection. A device backup needs one remote for the NAS. A cloud backup
also needs a remote for the cloud account.

```sh
rclone listremotes --long
```

See [rclone in a nutshell](RCLONE.md) to name a remote, set it up with
`rclone config` or inspect it with `rclone config redacted`. The guide
covers SFTP, Nextcloud and Google Drive. Keep credentials in rclone.

We'll use `nas-alex:` for the NAS connection and `homes/alex` for the
account folder. Replace these examples throughout with your own values.
Check that you can see the expected folders before continuing.

```sh
rclone lsd nas-alex:homes/alex
```

You also need permission to write there. For version history, the NAS remote
must support [moving or copying files on the server](https://rclone.org/docs/#backup-dir-string).

### 2. Create three local files

If you already have a `mynas.conf`, keep it and follow the
[multi-device guide](MULTI_DEVICE_CONFIG.md) to add a source.
For a new setup, create the folder and an empty exclusion list.

```sh
mkdir -p ~/.config/mynas/device/laptop-docs
touch ~/.config/mynas/device/laptop-docs/excludes.txt
```

Use a plain text editor for the two files below. In a terminal, you can open a
file with `nano` followed by its path. Save with Ctrl+O, press Enter, then
exit with Ctrl+X.

**`~/.config/mynas/mynas.conf`** controls which backups run.

```ini
NAS_HOME_PREFIX=homes
SOURCES=device/laptop-docs
NAS_PRUNE_COUNT=1000
NAS_PRUNE_AGE=3yr
LOG_ENABLED=true
LOG_VERBOSITY=1
```

**`~/.config/mynas/device/laptop-docs/config.conf`** connects your Documents
folder to the NAS. Keep the colon at the end of the remote name.

```ini
OWNER=alex
NAS_ACCOUNT=alex
NAS_REMOTE=nas-alex:
SOURCE_PATH=~/Documents
```

An empty **`excludes.txt`** adds no exclusions. To skip files, put one
[rclone pattern](https://rclone.org/filtering/) per line. For example,
`*.tmp` skips temporary files ending in `.tmp`.

### 3. Check the paths before copying

```sh
pixi run mynas check
pixi run mynas backup --dry-run
```

In the `check` output, look for your Documents folder on the left of the
arrow and the intended NAS account on the right. With the example settings,
the destination is `nas-alex:homes/alex/backups/device/laptop-docs`.

**Use a dedicated destination.** [Sync](https://rclone.org/commands/rclone_sync/)
can replace or remove files in `current/` to match the source. Stop if the
path is wrong, the source is unexpectedly empty, or another backup to the
same destination is still running.

### 4. Run and verify your first backup

```sh
pixi run mynas backup --source device/laptop-docs
```

Wait for `ok:`. Open the NAS in your file manager and check a file you know.
For example, `~/Documents/notes.txt` should appear at
`homes/alex/backups/device/laptop-docs/current/notes.txt`.

**First run shows `directory not found`?** When rclone checks for older
copies, it may report this because `versions/` doesn't exist yet. Confirm
that mynas printed `ok:` for this source and that your files are in
`current/`. If either check fails, review the [log](#watch-a-backup).

## Everyday commands

To find a backup ID, run this from the project folder.

```sh
pixi run mynas list
```

For example, after creating the Nextcloud files but before enabling that backup,
you might see this list.

```text
Backups
  device/laptop-docs
  cloud/nextcloud-alex (inactive)
```

Copy an active ID after `--source`. To enable an inactive backup, add its
ID to `SOURCES` in `mynas.conf` and run `pixi run mynas check`.
Listing IDs uses only local settings.

| I want to… | Command |
| --- | --- |
| Show backup IDs | `pixi run mynas list` |
| Check my settings | `pixi run mynas check` |
| Preview the commands | `pixi run mynas backup --dry-run` |
| Back up one source | `pixi run mynas backup --source device/laptop-docs` |
| Back up everything listed in `SOURCES` | `pixi run mynas backup` |
| List older versions | `pixi run mynas backup list` |
| Find a file across backups | `pixi run mynas backup search "notes.txt"` |

Backups run when you start them, one source at a time in `SOURCES` order.
If one fails, mynas continues and lists the failed sources at the end.
Fix the reported problem and retry that source with `--source`.

## Watch a backup

With logging enabled, `pixi run mynas check` shows the log path. On macOS, open a
**second terminal** and follow the log while the backup runs.

```sh
tail -f ~/Library/Logs/mynas/mynas.log
```

Press Ctrl+C in the second terminal to stop watching. The backup keeps running
in the first terminal. On Linux the usual log is `~/.local/state/mynas/mynas.log`.

## Recover a file

Suppose you edited or deleted `~/Documents/notes.txt` and need the previous
copy. Search using the path **relative to the source folder**. Here,
`Documents` is already the source, so search for `notes.txt`.

```sh
pixi run mynas backup search notes.txt --source device/laptop-docs
```

| Search result | Where to look inside the backup folder |
| --- | --- |
| `current` | `current/notes.txt` |
| A timestamp such as `20261219-103000` | `versions/20261219-103000/notes.txt` |

Open the NAS in your file manager. Copy the file to a separate local folder
and open it before replacing your working copy. Recovery is manual.

**Seeing `no versions` after the first backup is normal.** A version folder
holds only the files replaced or removed during that run. After a successful
sync, the example settings remove versions older than three years and keep
at most 1,000 version folders per source.

## Add another device or cloud account

To add Nextcloud to this example, [set up the cloud remote](RCLONE.md#nextcloud)
and [add it to mynas](RCLONE.md#add-a-cloud-backup-to-mynas).
The [multi-device guide](MULTI_DEVICE_CONFIG.md) covers separate NAS
accounts, shared OS exclusions and upgrades. Review the
[Mac mini exclusions](config/device/mac-mini/excludes.txt) before using that
example for a whole home folder. It skips Pictures, Movies, Music and the
two Nextcloud folders.

See the [configuration reference](SPEC.md) for all settings and log locations.
