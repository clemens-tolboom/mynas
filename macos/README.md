Run `./mynas --version` and `./mynas --help` in the extracted directory.
Use the full path to the executable from other directories.

The CLI uses `~/.config/mynas/mynas.conf` by default. If you set
`XDG_CONFIG_HOME`, it uses `$XDG_CONFIG_HOME/mynas/mynas.conf`.
Use `--config` to select another file for one command.

```sh
./mynas --config /path/to/mynas.conf check
./mynas --config /path/to/mynas.conf backup --dry-run --all
./mynas summary
./mynas summary --list
```

Use `./mynas summary --session ID` with an ID from `--list` to review
a previous run offline. The backup plan displays equivalent rclone commands.
Running those commands directly
would **perform the sync**. Only the mynas dry run is a preview.

When logging is enabled, `./mynas check` shows the log path. It defaults to
`~/.local/state/mynas/mynas.log`. An absolute `XDG_STATE_HOME` replaces
`~/.local/state`. Earlier logs under `~/Library/Logs/mynas/` stay in place.

For a new setup, edit a copy of `config/dist.mynas.conf`.
Set `NAS_HOME=home` when each SFTP login sees its own `home/` folder.
Verify that each `NAS_REMOTE` logs in as the intended person.
Under `SOURCES=`,
indent one ID per line without commas. Use `#` to disable a line.
Each ID needs a folder beside mynas.conf containing
config.conf and excludes.txt. For example, for `SOURCES=device/mac`, create
`device/mac/config.conf` with the following settings and an empty
`device/mac/excludes.txt`. Copy the supplied templates folder next to mynas.conf.

```ini
OWNER=Example
NAS_REMOTE=nas-example:
SOURCE_PATH=~/Documents
EXCLUDE_TEMPLATE=macos
```

Configure your own rclone remote before transferring data. Review retention
settings first. A real sync can replace files and prune old versions.

## Runtime

The CLI embeds librclone, the Go runtime and config validation defaults.
The local and alias backends use macOS CoreFoundation, Security, libresolv
and libSystem. They need no external rclone command or development tools.
Other backends may have additional requirements and were not tested here.
See LICENSES for third-party notices.

## Finder preview

The separate mynas.app uses SwiftUI and AppKit on macOS 13 or later.
It only runs checks and dry runs. On first launch the app creates
`~/Library/Application Support/mynas/preview.json` with this setting.

```json
{"configPath": "~/.config/mynas/mynas.conf"}
```

**Choose config…** remembers a different path for the app. **Use default**
resets it. **Use example** temporarily previews a bundled example without
changing the saved path. If your shell uses a custom XDG directory, choose
that file in the app too.

Removing the app or its preview.json leaves your CLI settings, source
folders and rclone credentials intact. The app recreates a missing pointer
on its next launch. It never creates or overwrites your backup settings.
