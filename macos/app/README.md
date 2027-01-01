# MyNas for Mac

Install **mynas.app** at `~/Applications/mynas.app` on an Apple silicon
Mac running macOS 13 or later. A green dot identifies the installed app.
Development copies under a MyNas source tree's `dist/` directory show
their installation status. Other locations display the
required path and quit before loading settings.

Choose **Latest backup** or **History** to read the current user's shared log.
**Configuration** shows the main settings and active profiles. **Diagnostics**
runs `mynas doctor` in the app's environment. Select text to copy it.
Review personal details before sharing.

**Check settings** validates your setup. **Backup plan** previews a sync.
Click any report button again to refresh its contents.

## Bundled commands

**Back up due sources** follows schedule and network rules.
**Force backup of all sources** ignores those rules and leaves timers unchanged.
Each button asks for confirmation. Both can replace destination files and
prune old versions. The app opens the selected script in Apple Terminal
with `open --background --hide -a Terminal`. You can quit MyNas. Keep
Terminal open until the backup finishes. If logging is enabled, refresh
**Latest backup** to see the result.

The files in `Contents/Resources/Commands/` use the bundled CLI and the
app's saved configuration. Opening a backup script directly runs it
immediately, without the app's confirmation.

| File | Action |
|---|---|
| Backup.command | Run due sources with `schedule --run`. Requires scheduler settings and checks the network. |
| Force Backup.command | Run `backup --all` regardless of schedule and Wi-Fi, leaving timers unchanged. |
| Backup Report.command | Show the latest logged backup. |
| History.command | List logged backup sessions with `summary --list`. |
| Check Settings.command | Validate settings and excludes with `check`. |
| Backup Plan.command | Preview all active sources with `backup --dry-run --all`. |
| Diagnostics.command | Run `doctor`. |
| Configuration.command | Show active settings. |

Opening or refreshing the app never starts a backup.

## Installation menu

- **Use App Mode** links `~/.local/bin/mynas` to the CLI in
  `~/Applications/mynas.app`. Replace the app in place to update it.
- **Use CLI Mode** copies linked components into your home folder.
  You can then remove the app. Existing standalone copies stay in place.
- **Update CLI Installation** replaces older standalone copies with
  newer bundled versions. It leaves links and newer versions alone.

**Show LaunchAgent in Finder** reveals the portable `local.mynas.schedule.plist`.
Copy it to distribute the optional on-demand check. It uses the receiving
user's `~/.local/bin/mynas schedule`. It has no timer and starts no backups.

Both modes can install the optional Spoon at `~/.hammerspoon/Spoons/MyNas.spoon`.
Follow its README to enable alerts. Reload Hammerspoon after updates.
Replaced items are saved under `~/Library/Application Support/mynas/Backups/`.

## Saved configuration

On first launch the app creates
`~/Library/Application Support/mynas/preview.json` with this setting.

```json
{"configPath": "~/.config/mynas/mynas.conf"}
```

The window shows the active path below the app name. Previously saved
configuration paths still apply.

Removing the app or its preview.json leaves your CLI settings, source
folders and rclone credentials intact. The app recreates a missing pointer
on its next launch. It never creates or overwrites your backup settings.
