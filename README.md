# mynas

Back up a folder on your computer or a cloud account to network storage
(a NAS). mynas uses [rclone](https://rclone.org/) to copy files. It keeps
the latest copy in `current/` and saves older copies of changed or deleted
files in `versions/`.

**Just added Nextcloud?** [Test it in rclone's Explorer](RCLONE.md#test-your-nextcloud-connection).
You can check the folder names before setting up a backup.

**Quick links** · [How files reach the NAS](RCLONE.md#what-happens-later-during-a-backup) · [Everyday commands](#everyday-commands)
· [Watch a backup](#watch-a-backup) · [Recover a file](#recover-a-file)

## Build the standalone executable

On x86-64 Linux or Apple silicon macOS, [install the build tools](RUST.md#set-up-a-new-machine)
and run this from the project root.

```sh
pixi run build
```

This builds or reuses librclone and puts the standalone executable in
`dist/mynas`. Check it with `./dist/mynas --version`.

## Try it without touching the NAS

Install [Pixi](https://pixi.sh/latest/installation/). The project supports
Apple silicon Macs and 64-bit x86 Linux. Open a terminal in the project
folder, where you see `pixi.toml`. **`pixi run mynas` runs Rust.**
On a new checkout, [set up Rust and build librclone](RUST.md#build-librclone)
first.

```sh
pixi run mynas --config config/dist.mynas.conf check
pixi run mynas --config config/dist.mynas.conf backup --all --dry-run
```

The first command checks the example settings and shows where each backup
would go. The second prints the rclone commands mynas would run. Neither
connects to the NAS or lists which files would change. **Don't paste the
printed commands back into your terminal.** They would start a real sync.

For [local Rust checks](RUST.md#try-the-local-commands) without building
librclone, use `pixi run mynas-local check`.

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

We'll use `nas-alex:` for the NAS connection and `home` for the
account folder. Replace these examples throughout with your own values.
Check that you can see the expected folders before continuing.

```sh
rclone lsd nas-alex:home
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
NAS_HOME=home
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
NAS_REMOTE=nas-alex:
SOURCE_PATH=~/Documents
```

An empty **`excludes.txt`** adds no exclusions. To skip files, put one
[rclone pattern](https://rclone.org/filtering/) per line. For example,
`*.tmp` skips temporary files ending in `.tmp`.

### 3. Check the paths before copying

```sh
pixi run mynas check
pixi run mynas backup --source device/laptop-docs --dry-run
```

In the `check` output, look for your Documents folder on the left of the
arrow and the intended NAS account on the right. With the example settings,
the destination is `nas-alex:home/backups/device/laptop-docs`.

**Use a dedicated destination.** [Sync](https://rclone.org/commands/rclone_sync/)
can replace or remove files in `current/` to match the source. Stop if the
path is wrong, the source is unexpectedly empty, or another backup to the
same destination is still running.

### 4. Run and verify your first backup

```sh
pixi run mynas backup --source device/laptop-docs
```

Look for `OK` in the final summary. Open the NAS and check a file you know.
For example, `~/Documents/notes.txt` should appear at
`home/backups/device/laptop-docs/current/notes.txt`.

**First run shows `directory not found`?** When rclone checks for older
copies, it may report this because `versions/` doesn't exist yet. Confirm
that mynas printed `OK` for this source and that your files are in
`current/`. If either check fails, review the [log](#watch-a-backup).

## Everyday commands

To find a backup ID, run this from the project folder.

```sh
pixi run mynas list
pixi run mynas backup
```

Both print the same IDs. Bare `pixi run mynas backup` never starts a sync.

For example, after creating the Nextcloud files but before enabling that backup,
you might see this list.

```text
Backups
  device/laptop-docs
  cloud/nextcloud-alex (inactive)
```

In `mynas check`, `.../excludes.txt` belongs to the source directly above it.
Shared files such as `templates/macos/excludes.txt` are relative to the
folder containing `mynas.conf`. Inactive backups appear with `warn`.
Only active backups are validated.

Copy an active ID after `--source`. For longer lists, put one indented
ID per line under `SOURCES=` in `mynas.conf`. Backups run in that order.

```ini
SOURCES=
    device/laptop-docs
    # cloud/nextcloud-alex
```

Remove the `#` to enable Nextcloud, then run `pixi run mynas check`.
Keep at least one source active. Single-line comma-separated lists still work.

| I want to… | Command |
| --- | --- |
| Show the Rust CLI, core and librclone versions | `pixi run mynas --version` |
| Show backup IDs | `pixi run mynas list` or `pixi run mynas backup` |
| Check my settings | `pixi run mynas check` |
| Preview one source | `pixi run mynas backup --source device/laptop-docs --dry-run` |
| Preview all active sources | `pixi run mynas backup --all --dry-run` |
| Back up one source | `pixi run mynas backup --source device/laptop-docs` |
| Back up everything listed in `SOURCES` | `pixi run mynas backup --all` |
| Show the latest logged backup | `pixi run mynas summary` |
| List backup sessions | `pixi run mynas summary --list` |
| List older versions | `pixi run mynas backup list` |
| Find a file across backups | `pixi run mynas backup search "notes.txt"` |

`pixi run mynas backup` alone lists the backup IDs so you can choose
`--source` or `--all`. Dry runs require the same choice.
Backups run when you start them, one source at a time
in `SOURCES` order.
If one fails, mynas continues and lists the failed sources at the end.
Fix the reported problem and retry that source with `--source`.

## Schedule device and cloud backups

The scheduler runs directly with Python 3.9+ on Linux and macOS.
Both a checkout and an installed copy read one complete file,
`~/.config/mynas/schedules.env` (or `$XDG_CONFIG_HOME/mynas/schedules.env`).
For first-time setup, copy [config/dist.schedules.env](config/dist.schedules.env)
there and edit all six settings. The scheduler prints the selected path and
effective settings before checking backups.

Use `--config FILE` to replace the user file for one invocation. No files are
merged. The scheduler never searches the checkout for settings.

| Command | Purpose |
| --- | --- |
| `./bin/mynas-schedule.py` | Check the user schedule, including NAS access, without starting backups. |
| `./bin/mynas-schedule.py --config ./dev.schedules.env --dry-run` | Preview real sources with local development settings. |
| `./bin/mynas-schedule.py --config ./test.schedules.env --dry-run` | Preview two fictitious sources with the bundled stub. |
| `python3 -B -m unittest bin/test_mynas_schedule.py` | Run the scheduler tests offline. |

For local development, copy the template to `dev.schedules.env` in the
project root and set `MYNAS=./dist/mynas`. Git ignores this file.
If migrating from `.schedule.env`, copy your values into the complete file.

`--config` selects scheduler settings only. The real executable still uses
your backup sources and destinations. The scheduler still uses the same
success timestamps unless you set a separate `XDG_STATE_HOME`.
Use `--dry-run` for offline tests. Normal diagnostics probe the NAS even
when network identification fails. With `--run`, that failure stops the
scheduler before the probe.

Set `NAS_PROBE_PATH` to an rclone folder the scheduler can list, such as
`nas-carol:home`. If this check fails, all due backups wait for the next check.
Set `SSID` to your Wi-Fi name.
For a fixed machine, set `STATIONARY=true` to skip network identification.
Use `MYNAS=auto` or specify the executable path relative to the settings file
or as an absolute path. Command-line options take precedence.
Only `--run` enables backups.

Run `./bin/mynas-schedule.py --dry-run` for an offline
preview of due sources. This prints the planned rclone commands without
contacting the NAS or changing the schedule. Do not execute the printed commands.

Device sources are due every **1 hour** and cloud sources every **24 hours**.
Override either interval with `--device-hours` or `--cloud-hours`.
The scheduler passes all due sources to one invocation using repeated
`--source` options. Each run creates one session. Previews also use one
invocation. Use mynas 0.1.42 or later with this scheduler.
Manual and scheduled backups share `~/.local/state/mynas/transfer.lock`
(or `$XDG_STATE_HOME/mynas/transfer.lock`). A second live backup exits
with code 75. The scheduler treats contention as a skip. Summaries, searches
and dry runs remain available. Leave both lock files in place. The OS
releases each lock when its holder exits.

Each source's interval starts when its scheduled backup succeeds.
Failed sources stay due for the next check.

For a fixed machine, check NAS access with `./bin/mynas-schedule.py --stationary`.
Use `--nas-probe-path` to override the read-only probe path.
The backup destinations come from the source configs.

To run due backups on that machine, use the following command.

```sh
./bin/mynas-schedule.py --stationary --run
```

The script exits after one pass. For automatic backups, have a user timer
invoke it every five minutes with absolute paths and rclone on PATH.
Use `--no-stationary` to require Ethernet or the configured Wi-Fi name. Linux uses `ip` and `nmcli` for that check.

### Optional Hammerspoon alerts on macOS

Copy [MyNas.spoon](macos/hammerspoon/MyNas.spoon/) to
`~/.hammerspoon/Spoons/`. It works without the mynas Mac app.
Add these lines to your existing `~/.hammerspoon/init.lua` and reload.

```lua
hs.loadSpoon("MyNas")
spoon.MyNas:start()
```

Test with `open hammerspoon://mynas`. See the [Spoon guide](macos/hammerspoon/MyNas.spoon/README.md)
for home router alerts and migration from the earlier Lua modules.

The scheduler detects the installed Spoon and sends alerts for manual and
automated invocations. Checks and previews show how many sources are due.
A live run reports the start, then the success count and elapsed time.
A skipped run explains why. The URL handler can only display messages.
It never starts a backup. Notification delivery errors leave the scheduler
exit status and backup timers unchanged.

## Backup summaries

Each backup ends with a table showing each source's start, stop, duration
and status, followed by totals. Times include pruning. Use `-vv` for the
destination and version paths. The table also appears when logging is off.

To review earlier runs, use the local log. These commands work offline.

```sh
pixi run mynas summary                  # Latest logged session
pixi run mynas summary --list           # One line per session
pixi run mynas summary --session ID     # Replace ID with one from --list
pixi run mynas summary --date 20261228  # Local start date
pixi run mynas summary --all            # Every logged session
```

For machine-readable output, use `mynas summary --json` for the latest
session or `mynas summary --session ID --json` for a specific one.
`mynas summary --all --json` returns an array. Adding `--json` to a live
backup sends the same session object to stdout even when logging is off.
Check each source's `status` on partial failures. The process still exits
with a nonzero code and diagnostics go to stderr.

The standalone `./dist/mynas summary` reads the same log. A missing finish
record can mean a backup is still running or was interrupted. Older logs
have no session IDs. The report marks their grouping as estimated.

## Watch a backup

Set `LOG_VERBOSITY` in `mynas.conf` for routine backups, or override it
for one run.

| Setting | CLI override | What you'll see |
|---|---|---|
| `0` | — | NOTICE, warnings, errors and the backup result |
| `1` | `-v` | INFO, including transfers and statistics |
| `2` | `-vv` | DEBUG, including backend diagnostics and file paths |

With `LOG_VERBOSITY=1`, no flag and `-v` give the same output level.
`-vv`, `-v -v` and `-vvvv` all select DEBUG. Use DEBUG for troubleshooting
and check the output for private information before sharing it.

Diagnostics go to the terminal. `LOG_ENABLED=true` also saves them to
`mynas.log`. A dry run only prints the proposed command.

With logging enabled, `pixi run mynas check` shows the log path. On macOS
and Linux, open a **second terminal** to follow the default log.

```sh
tail -f ~/.local/state/mynas/mynas.log
```

If you set `XDG_STATE_HOME` to an absolute path, follow
`$XDG_STATE_HOME/mynas/mynas.log` instead. Press Ctrl+C to stop watching.
The backup keeps running in the first terminal.

Earlier macOS releases write to `~/Library/Logs/mynas/mynas.log`.
Upgrading leaves that history in place. The first logged operation with
the new version creates the new log.

If Google Drive reports `Duplicate object found in source - ignoring`,
[list the duplicates and keep both copies](KISS.md#google-drive-duplicates).

## Recover a file

Suppose you edited or deleted `~/Documents/notes.txt` and need the previous
copy. Search using the path **relative to the source folder**. Here,
`Documents` is already the source, so search for `notes.txt`.

```sh
pixi run mynas backup search notes.txt --source device/laptop-docs
```

For a filename starting with a dash, put the options first and use
`--` before the name, as in `pixi run mynas backup search -- -dash.txt`.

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

See [KISS.md](KISS.md) to prepare a separate MacBook Air setup on a Mac
mini, including rclone authorization and a first backup.

To add Nextcloud to this example, [set up the cloud remote](RCLONE.md#nextcloud)
and [add it to mynas](RCLONE.md#add-a-cloud-backup-to-mynas).
The [multi-device guide](MULTI_DEVICE_CONFIG.md) covers separate NAS
accounts, shared OS exclusions and upgrades. Review the
[Mac mini exclusions](config/device/mac-mini/excludes.txt) before using that
example for a whole home folder. It skips Pictures, Movies, Music and the
two Nextcloud folders.

See the [configuration reference](SPEC.md) for all settings and log locations.

## Security

mynas copies files over the connection you give rclone. For a NAS WebDAV
remote over HTTPS, rclone verifies the server's TLS certificate.

**If you see `x509: certificate is using a broken key size`** (or `key too weak`),
the NAS is serving an old certificate. Synology's factory self-signed cert is a
common case: it uses a 1024-bit RSA key, is named `synology.com`, and has no
Subject Alternative Name for `nasi.local`. Modern clients reject that key even
when TLS 1.3 and the ciphers are fine.

See [rclone tls fail](https://rclone.org/faq/#why-does-rclone-fail-to-connect-over-tls-but-another-client-works)

Check the certificate with normal tools:

```sh
curl -vk https://nasi.local:5006/ -o /dev/null
echo | openssl s_client -connect nasi.local:5006 -servername nasi.local 2>&1 | head -15
```

Look for `Server certificate` / `subject` in the curl output and `Public-Key`
/ `verify error` in the openssl output. A 1024-bit key is the problem.

**Fix the certificate on the NAS** (DSM: Control Panel → Security → Certificate).
Replace it with a 2048-bit RSA or ECDSA certificate whose Subject Alternative
Name includes the name you connect to (for example `DNS:nasi.local` and the
NAS IP). Assign it to the services that use it (WebDAV Server and System
default are the usual ones).

**Trust is the tradeoff — pick the option that fits your devices:**

- **Public domain you control:** use Let's Encrypt in DSM. It is trusted by
  macOS, Linux, Windows, Android and iOS with no per-device setup, and it
  renews automatically. A `.local` name cannot get a public certificate.
- **LAN-only / `.local` name:** create a certificate (or a small private CA)
  with the right key size and SAN. Every device that connects must trust that
  certificate or CA once (macOS Keychain, Linux CA store, Android/iOS
  certificate install, Windows certificate store). Trusting a private CA once
  means later certificate renewals do not need a per-device change.
- **rclone/mynas only:** keep the certificate file on the client and pass it to
  rclone with `--ca-cert /path/to/cert.pem` (or `ca_cert` in the remote
  config). This avoids OS trust changes but covers only rclone connections.
- **Temporary / trusted LAN only:** `rclone --no-check-certificate` or plain
  HTTP WebDAV on port 5005. Both skip verification; plain HTTP also sends
  credentials without TLS.

### Synology DSM (WebDAV)

This is the concrete case that triggered the note above: a Synology NAS serving
WebDAV on `https://nasi.local:5006` with DSM's factory self-signed certificate
(`Synology Inc. CA`, `CN=synology.com`, 1024-bit RSA, no Subject Alternative
Name). rclone/Go rejects it as `x509: certificate is using a broken key size`.

**1. Confirm the problem**

```sh
echo | openssl s_client -connect nasi.local:5006 -servername nasi.local 2>&1 | head -15
```

You should see `verify error ... key too weak` and `Server public key is 1024 bit`.
Also check which services use the certificate in DSM: Control Panel → Security
→ Certificate. The factory cert is often assigned to WebDAV Server, FTPS,
System default and Synology Storage Console Server.

**2. Create a replacement certificate (on your computer)**

DSM's own self-signed wizard may still generate a weak/unnamed cert on older
versions, so generating it locally is the predictable path:

```sh
openssl req -x509 -nodes -newkey rsa:2048 -sha256 -days 3650 \
  -keyout nasi.key -out nasi.crt \
  -subj "/CN=nasi.local" \
  -addext "subjectAltName=DNS:nasi.local,DNS:nasi,IP:192.168.8.173"

openssl x509 -in nasi.crt -noout -subject -ext subjectAltName
```

Replace `nasi.local` / `nasi` / the IP with the names and address you actually
use. Drop the `IP:` entry if the address changes.

**3. Import and assign it in DSM**

- Control Panel → Security → Certificate → **Add** → **Add a new certificate**.
- Choose **Import certificate**.
- Private key: `nasi.key`. Certificate: `nasi.crt`. (Leave intermediate empty.)
- After import, click **Settings** / **Configure** and assign the new certificate
  to the same services the old one served (at least WebDAV Server and System
  default). DSM restarts the affected services.

Do not delete the old certificate until the new one is assigned and verified.

**4. Verify the new certificate**

```sh
echo | openssl s_client -connect nasi.local:5006 -servername nasi.local 2>&1 | head -15
# expect: Server public key is 2048 bit (or ECDSA) and no "key too weak"
```

**5. Trust it on clients**

Because this is a self-signed/LAN certificate, every device must trust it once
(or trust your private CA once). This is the unavoidable cost for a `.local`
name:

- macOS: `sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain nasi.crt`
- Linux (Debian/Ubuntu): copy `nasi.crt` to `/usr/local/share/ca-certificates/` and run `sudo update-ca-certificates`
- Android/iOS: install the certificate/profile and enable trust for it (exact
  menus vary by version).
- rclone only (no OS trust change): `rclone --ca-cert /path/to/nasi.crt ...` or
  set `ca_cert = /path/to/nasi.crt` in the remote config.

If you have a public domain for the NAS, prefer a Let's Encrypt certificate in
DSM instead — it removes the per-device trust step entirely.
