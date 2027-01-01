# MyNas app and CLI

## Installation hint · Mac app and CLI

The Mac app shows a persistent dot with an accessible label beside the title.
Non-green states include a short explanation.

| Example | Meaning |
|---|---|
| 🟢 MyNas 0.1.66 | Running the installed copy, including a link to it |
| 🟠 MyNas 0.1.66 · Other copy, same version | A different copy matches the installed version |
| 🔴 MyNas 0.1.69 · Newer than installed 0.1.66 | A different copy is newer |
| 🔴 MyNas 0.1.65 · Older than installed 0.1.66 | A different copy is older |
| 🟠 MyNas 0.1.69 · No installation found | No local version to compare |

**Every interactive `mynas` invocation** prints one hint on stderr, including help,
version, errors, Pixi and distribution builds. The CLI uses a coloured
dot in terminals and plain text with `NO_COLOR` or `TERM=dumb`. Redirected
stderr, including LaunchAgent logs, receives no hint. The hint leaves stdout,
JSON and exit codes unchanged.

Compare against the local installation. A future online update check can
show available releases separately. Green says which copy is running.

## Identifying the installed copy

- **macOS app** — Require `~/Applications/mynas.app`. Allow development
  copies under `dist/` in a MyNas checkout or extracted source tree.
  A folder named `dist` alone is insufficient. Otherwise show
  “Move mynas.app to ~/Applications/mynas.app and reopen it.” Then quit
  before reading settings, creating files or running commands.
- **CLI** — Resolve symlinks before comparing the running executable with
  `~/.local/bin/mynas` on macOS and Linux. An unreadable version or broken
  link shows an orange “Cannot verify installation” hint.
  A standalone installation stays green after the app is removed.

## Future apps

- **Android** — Distinguish debug and release builds by package and build
  identity. ADB can install either. Decide how to compare separate installs
  when the release version is unavailable.
- **Windows and Linux apps** — Use the same display rules. The installed
  locations still need to be defined.

## What the Swift app does today

- Shows the version and active configuration path. Saves the selected path
  in `~/Library/Application Support/mynas/preview.json`.
- Shows the latest backup, history, configuration and diagnostics. Checks
  settings and previews a backup plan without starting a transfer.
- Asks before launching a scheduled or forced backup in Apple Terminal.
  A forced backup bypasses schedule and network rules.
- **App Mode** links the CLI and optional Hammerspoon Spoon to the app.
  **CLI Mode** copies them so the app can be removed. **Update CLI
  Installation** updates older standalone copies and preserves backups.
- **Show LaunchAgent in Finder** reveals today's on-demand check. The
  proposed installer would register it in either mode and trigger
  `mynas schedule --run` every five minutes. The CLI would honour
  `SCHEDULE_ENABLED` in `mynas.conf`.

See the [Mac app guide](macos/app/README.md) and [scheduler notes](SCHEDULER.md).
