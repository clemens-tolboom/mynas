# Which terminal is reaching the NAS?

**On macOS, try the same read-only command in Apple Terminal first.**
Name the app when reporting a result. A command run by Codex tests the
Codex shell, even when the user types it into the Codex conversation.

## What we saw on 2026-12-29

| Terminal | Result on this Mac |
| --- | --- |
| Apple Terminal.app | Connected to `nasi.local` and saw `backups` in `/home`. |
| Codex shell | rclone reported `No route to host`. Native SFTP succeeded on another attempt. |
| VS Code integrated terminal | The user also saw local network failures here. |

Restarting and upgrading Codex did not settle the issue. The underlying
cause remains unconfirmed. Recheck after changes to the apps or macOS.

## First check

Run this in Apple Terminal and the affected app, close together in time.
Substitute the remote for the account being tested.

```sh
rclone lsd nas-bob:home -vv --low-level-retries 1 --retries 1
```

Look for `backups`. If Apple Terminal works and another app fails,
check **System Settings → Privacy & Security → Local Network** for that
app. [Apple explains how macOS attributes network access](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy).
Keep the NAS settings, IPv6 and backup paths unchanged while comparing.

## Check SFTP directly

In Apple Terminal, replace Bob’s example key path and login with the ones
for the NAS account being tested.

```sh
sftp -i ~/.ssh/id_ed25519_bob_nas bob@nasi.local
```

At the `sftp>` prompt, run each line separately.

```text
pwd
ls home/backups
ls /home/backups
bye
```

This login started at `/`, so both paths worked. Keep `NAS_HOME=home`
for this setup. A `No route to host` error occurs before SFTP checks
the path. Investigate `directory not found` separately after connecting.

Report failed checks promptly with the app, account and exact error.
If only the Codex shell was tested, say so. A successful listing confirms
read access in that session. It cannot verify a scheduled backup or writes.
