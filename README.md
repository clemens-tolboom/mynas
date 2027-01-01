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
pixi run -e librclone build
```

The build produces `dist/mynas` and `dist/release.json`.
Check the binary with `./dist/mynas --version`.

## Check an installation

The CLI shows its version and [installation status](GUI.md) when stderr
is a terminal. Redirected error logs receive no hint. Green identifies the installed executable, orange a separate
copy at the same version or an unavailable comparison, and red a different
version. The hint compares local copies only.

Run `mynas doctor` for an offline comparison with the running CLI's
embedded release manifest. To compare your installed copy with a new
build before upgrading, run the installed CLI from the project root.

```sh
~/.local/bin/mynas doctor --manifest dist/release.json
```

The command checks the running CLI, core and librclone build pin. On macOS
it also looks for the optional Finder app and MyNas Spoon. Missing optional
components are fine. Run `mynas manifest` to print the embedded expectations.
Use `doctor --json` for [structured results](RUST.md#release-manifest).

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

Run `mynas doctor` for an offline check of the installation, configuration,
remote definitions and SSH file references. Use `mynas doctor --json` for
a structured report. For SFTP, doctor looks for the configured hostname
and port in the selected known-hosts file. Hashed names and patterns may
require a live check. Only a connection verifies the server's key.

Scheduling uses the same `mynas.conf` as manual backups. Copy the five
`SCHEDULE_*` settings from [the template](config/dist.mynas.conf) into
your device's configuration and adjust them. Omit the entire group for
manual backups only. The standalone CLI includes librclone.

| Command | What happens |
| --- | --- |
| `mynas schedule --dry-run` | Preview due sources offline without changing timers. |
| `mynas schedule` | Check the network, transfer lock and NAS read access. |
| `mynas schedule --run` | Back up all eligible sources once and exit. |

The schedule table lists due sources oldest first. **Due since** uses
the last scheduled success plus the interval. **Last run** and **Last run
took** use the latest logged backup for that source, including manual runs.
A dash indicates missing information. Transfers still follow `SOURCES` order.

Only **`--run`** starts backups. On a laptop, leave `SCHEDULE_STATIONARY=false`.
The default route must use Ethernet or the exact configured Wi-Fi name.
If macOS hides the name, a live run skips Wi-Fi. On a fixed machine,
`SCHEDULE_STATIONARY=true` permits any network. Both modes require read access to
`SCHEDULE_NAS_PROBE_PATH`. Each source sets its own backup destination.
Linux uses `ip` and `nmcli` to identify the network.

Each successful scheduled backup starts its own interval, normally one
hour for devices and 24 hours for cloud accounts. The scheduler records
each success before starting the next source. If a run is interrupted,
completed sources keep their intervals. Failed and unfinished sources stay due.
Manual backups share the transfer lock and leave schedule timers alone.
Lock files remain on disk. The OS releases the locks when the holder exits.

For development, `mynas --config ./dev.mynas.conf schedule --dry-run`
selects one complete configuration. Source folders sit beside that file.
Command-line options override its settings for one invocation.
Use a separate `XDG_STATE_HOME` to isolate timers and locks. Run
`pixi run check-isolated` to test with temporary local destinations.

### Events

With `LOG_ENABLED=true`, MyNas records progress in `mynas.log` even when
notifications are unavailable. These commands read the log offline.

- `mynas events` shows the latest manual or scheduled backup. It includes
  the start, each source's start and result, and the final totals.
  An interrupted backup shows progress up to the interruption.
- `mynas events --all` also includes scheduler checks, previews, skips and
  earlier backups. A scheduled preview can append events to the log but
  leaves backup timers alone. Older Hammerspoon records appear as readable
  events where available.

For example, a two-source backup produces six events. Durations use minutes
and seconds.

```text
2027-01-01T14:00:00+01:00 Backup started: 2 selected
2027-01-01T14:00:00+01:00 device/mac started
2027-01-01T14:03:12+01:00 device/mac completed in 3:12
2027-01-01T14:03:12+01:00 cloud/photos started
2027-01-01T14:11:24+01:00 cloud/photos completed in 8:12
2027-01-01T14:11:24+01:00 Backup completed: 2/2 successful in 11:24
```

MyNas forwards each event to the platform provider even with logging off.
Delivery errors go to stderr and, when enabled, the diagnostic log. They
leave backup results and timers unchanged. Linux desktop sessions use
`notify-send`. The Windows toast adapter requires a registered `MyNas`
AppUserModelID. The Android CLI adapter requires Termux and Termux:API.
The current release targets macOS and Linux. See [scheduling](SCHEDULER.md)
for the on-demand Mac trigger.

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

Use MyNas.spoon 1.0.2 or newer for per-source alerts. A new alert
replaces the preceding one even if its six seconds have not elapsed.
Use `mynas events --all` to review the sequence. Use
`hammerspoon://mynas?action=open` to open the [Mac app](macos/app/README.md)
without starting a backup.

## View configuration

Run `mynas config` or select **Configuration** in the Mac app to read the
main settings and active source profiles. Review names, paths and network
details before sharing. The report excludes comments and rclone credentials.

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
