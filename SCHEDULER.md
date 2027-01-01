# MyNas scheduling

Each device supplies a trigger. `mynas-core` decides what is due and persists
the schedule. The [current CLI](README.md) already supports one check per
invocation. Router MAC checks, confirmation and postponement are proposed.

## macOS LaunchAgent

Use a per-user [LaunchAgent](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingLaunchdJobs.html)
in `~/Library/LaunchAgents/`. The [plist source](macos/cli/local.mynas.schedule.plist.in)
runs the installed CLI on demand without opening Terminal. It is available
while logged in, including when locked. It stops at logout, even on the Mac mini.

### 1. Install the distributed plist once

`pixi run -e librclone package-macos` places `local.mynas.schedule.plist`
in `dist/`, the CLI archive and the app's `Contents/Resources/`. In the app,
choose **Installation → Show LaunchAgent in Finder**. All three copies
resolve the current user's home at runtime.

Install the CLI at `~/.local/bin/mynas` first. From the directory containing
the distributed plist, install a new agent with these commands.

```sh
agent="$HOME/Library/LaunchAgents/local.mynas.schedule.plist"
mkdir -p "$HOME/Library/LaunchAgents"
test ! -e "$agent" && plutil -lint local.mynas.schedule.plist &&
  install -m 600 local.mynas.schedule.plist "$agent" &&
  launchctl bootstrap "gui/$(id -u)" "$agent"
```

### 2. Trigger a single read-only check

```sh
launchctl kickstart "gui/$(id -u)/local.mynas.schedule"
```

### 3. Verify after the process finishes

```sh
launchctl print "gui/$(id -u)/local.mynas.schedule" | grep -E 'state =|runs =|last exit code'
tail "$HOME/Library/Logs/mynas/schedule.out.log" "$HOME/Library/Logs/mynas/schedule.err.log"
```

Look for `[OK] NAS read access` in the latest check and exit code 0.
The logs append across checks. See [terminal troubleshooting](skills/terminal.md)
if the probe fails. To unload the agent for this session, run
`launchctl bootout "gui/$(id -u)/local.mynas.schedule"`.

### Before enabling a timer

The proposed interval is 300 seconds (`StartInterval`). Leave it unset
while testing permissions. Each check can produce a Hammerspoon alert.

On the Mac mini (2027-01-01), the first agent check failed with
`no route to host` (exit 2). The user saw a permission prompt. Apple Terminal
succeeded, then the unchanged agent confirmed NAS read access twice (exit 0).
The timing of the permission grant may explain the initial failure.
Check access to the configured source folders separately before enabling transfers.
[Apple's Local Network guidance](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)
explains why Terminal access does not carry over to an agent and why a
short-lived process can exit before a permission prompt appears.

Today, `mynas schedule` only checks. `mynas schedule --run` starts eligible
backups without asking. Keep automatic runs disabled on Saskia's laptop
until the confirmation flow below exists.

Hammerspoon is already running and can keep handling alerts. MyNas.app
only needs to open when a decision is required. Avoid a second polling timer.

## Proposed settings in each device's mynas.conf

| Setting | Saskia's laptop | Mac mini |
|---|---|---|
| `SCHEDULE_REQUIRE_UNLOCKED` | `true` | `false` |
| `SCHEDULE_REQUIRE_CONFIRMATION` | `true` | `false` |
| `SCHEDULE_POSTPONE_MINUTES` | `30` | Ignored without confirmation |

Set `SCHEDULE_ROUTER_MAC` to the home gateway's LAN MAC on devices that
must run only at home. When configured, require a match on both Ethernet
and Wi-Fi, even in stationary mode. Skip if the gateway cannot be identified.

## When a check fires

1. Skip if postponed, nothing is due, or the network or session fails the
   device's rules. Check NAS access before interrupting the user.
2. If confirmation is required, open one foreground window. Keep it visible
   until answered. A missing UI, dismissal or silence never authorizes a run.
3. Before starting, recheck the session, network and due sources and acquire
   the existing transfer lock. Only run sources the user approved when
   confirmation is enabled. Record success separately for each source.

### Example at 14:30

Show the oldest due time first. Read the last run and duration from the log.
Show a dash when history is missing.

| Source | Due since | Last run | Last run took |
|---|---|---|---:|
| Google Drive | 12:00 | 1 day, 2:30 hours ago | 13 min |
| Documents | 14:00 | 1:30 hours ago | 3 min |
| Photos | 14:15 | 1:15 hours ago | 8 min |

**Postpone 30 min** saves one device-wide deadline of 15:00 in schedule
state. Suppress the whole prompt until then. Keep every source's original
due time and last success unchanged. Recompute the list at the next check.

**Start backup** approves the displayed list. Sources that become due while
the window is open wait for the next check.

## Other platforms

Candidate triggers are a systemd user timer on Linux, Task Scheduler on
Windows and WorkManager on Android. Each platform supplies session and
network information and a confirmation UI where required. Polling frequency
can vary by platform without changing backup intervals.
