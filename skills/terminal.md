# Which terminal is reaching the NAS?

> [!IMPORTANT]
> **Inform the user before running any `open -a` command.**
> Show the exact command, name the app that will open and explain what
> it will run or access. Even a read-only check can open a visible window.
> If access was denied, explain the denial first and follow the
> [user guidance](user.md#when-access-is-denied).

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

## Run a read-only check in Apple Terminal without AppleScript

On the Mac mini, AppleScript returned `-1743` when asked to control
Terminal. Opening a `.command` file let Terminal run the check under
its own macOS network permissions.

1. Create an executable `scratch/mini-check.command` with a shell shebang
   and the read-only command `"$HOME/.local/bin/mynas" schedule`.
   Leave out `--run`. Save output and the command's exit status to a
   fresh log using an absolute path under the project's `scratch/` directory.
2. Review the script and **inform the user before launching Terminal**.
   From the project root, run `open -a Terminal scratch/mini-check.command`.
3. Check the log for completion and the scheduler's exit status.
   A successful `open` only confirms that macOS accepted the launch request.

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
