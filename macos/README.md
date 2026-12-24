Run `./mynas --version` and `./mynas --help` in the extracted directory.
Use the full path to the executable from other directories.

With an existing setup, replace the path below with your main settings file.

```sh
./mynas --config /path/to/mynas.conf check
./mynas --config /path/to/mynas.conf backup --dry-run --all
```

The plan displays equivalent rclone commands. Running those commands directly
would **perform the sync**. Only the mynas dry run is a preview.

For a new setup, edit a copy of `config/dist.mynas.conf`. Replace SOURCES with
your own source IDs. Each ID needs a folder beside mynas.conf containing
config.conf and excludes.txt. For example, for `SOURCES=device/mac`, create
`device/mac/config.conf` with the following settings and an empty
`device/mac/excludes.txt`. Copy the supplied templates folder next to mynas.conf.

```ini
OWNER=Example
NAS_ACCOUNT=demo
NAS_REMOTE=nas:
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

The separate mynas.app preview uses SwiftUI and AppKit on macOS 13 or later.
It opens a bundled example and only runs checks and dry runs. Choose your
own mynas.conf to preview it. No installation or config changes are needed.
