# Standalone CLI for Apple silicon

Open Terminal in the extracted folder. The executable includes librclone.
You can check and preview an existing setup without a separate rclone install.

```sh
./mynas --help
./mynas doctor
./mynas check
./mynas backup --dry-run --all
./mynas summary --list
```

The preview prints commands that would perform a real sync if you ran them.
It does not check NAS access. Use `./mynas --config /path/to/mynas.conf check`
to select a different configuration.

## Check an installed release

The archive includes `release.json`. To compare your installed CLI with
this release, run `~/.local/bin/mynas doctor --manifest ./release.json`
from the extracted folder. The app and MyNas Spoon are optional.
The comparison works offline and leaves your installation unchanged.

## First setup

The default configuration is `~/.config/mynas/mynas.conf` or
`$XDG_CONFIG_HOME/mynas/mynas.conf`. The archive includes a settings
template and exclusion rules. Supply your own source profiles and remotes.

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

## Optional scheduling

Edit the five `SCHEDULE_*` settings in `mynas.conf` using
`config/dist.mynas.conf` as a guide. Set the Wi-Fi name and NAS probe path.
Leave `SCHEDULE_STATIONARY=false` on laptops. For manual backups only,
omit all five settings.

Use `./mynas schedule --dry-run` for an offline preview and
`./mynas schedule` to check NAS access. Only `./mynas schedule --run`
starts due backups. Each invocation exits after one pass.

The included `local.mynas.schedule.plist` runs an on-demand check through
`~/.local/bin/mynas`. Install the CLI there first. For a new agent, run
these commands from the extracted folder.

```sh
mkdir -p "$HOME/Library/LaunchAgents"
agent="$HOME/Library/LaunchAgents/local.mynas.schedule.plist"
test ! -e "$agent" && install -m 600 local.mynas.schedule.plist "$agent" &&
  launchctl bootstrap "gui/$(id -u)" "$agent" &&
  launchctl kickstart "gui/$(id -u)/local.mynas.schedule"
```

Check `~/Library/Logs/mynas/schedule.out.log` and `schedule.err.log`.
The agent has no timer and never starts backups.

See `LICENSES/` for third-party notices.
