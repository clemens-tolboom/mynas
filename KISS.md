OMG so much info after this block

Bob and Alice are example users. Substitute your own account names,
remote names and SSH key paths before running these commands.

## rclone

- copy a rclone remote removing secrets
- run ie `rclone config reconnect microsoft-onedrive-alice:`
- make sure cookies for service are removed
- trigger the web connect
- check rclone remotes for working `rclone gui`

## NAS

- backup data is stored in user home
- created ssh key for particular user-nas combination 
- make sure user has sftp connection to NAS
- 

### key

```shell
ssh-keygen -t ed25519 \
  -f ~/.ssh/id_ed25519_alice_nas \
  -C "alice@nas"
```

### passphrased?!

```shell
ssh-add ~/.ssh/id_ed25519_alice_nas
```

### Paste buffer

```shell
pbcopy < ~/.ssh/id_ed25519_alice_nas.pub
```

### As admin on NAS

on user path `.ssh/authorized_keys` append public key

## rclone

Make sure a user specific NAS entry is configured in rclone.conf


EOF OMG

# From Bob’s Mac mini to Alice’s MacBook Air

Start with **one backup**, `device/macbook-air`, from Alice’s home folder
to her NAS account. Set up a separate rclone config on the mini. The Air
can run the standalone mynas executable without installing rclone.

1. Copy the exclusion rules and give the Air its own device profile.
2. Authorize Alice’s accounts in a separate `rclone.conf` on the mini.
3. Transfer the set privately, check the destination and run one backup.

## Where are my device settings?

These paths are relative to Bob’s home folder. The repository’s
`config/` folder holds examples. Bob’s NAS remote is `nas-bob:`.

| File under `~/.config/` | Purpose |
| --- | --- |
| `mynas/mynas.conf` | Enabled sources, retention and logging |
| `mynas/device/mac-mini/config.conf` | Owner, NAS remote and source folder |
| `mynas/device/mac-mini/excludes.txt` | Mac mini exclusions |
| `mynas/templates/macos/excludes.txt` | Shared macOS exclusions |
| `rclone/rclone.conf` | Private logins and tokens. Keep this file on the mini. |

## 1. Prepare a fresh set on the Mac mini

Run steps 1 and 2 in one Terminal window, starting in this project.
Stop on any error. This example uses the **Apple silicon** release.
On the Air, check that `uname -m` reports `arm64` before using it.
Linux needs its own executable and the Linux exclusion template.

```sh
umask 077
kit=$(mktemp -d /private/tmp/mynas-alice.XXXXXXXX)
echo "$kit"
src="$HOME/.config/mynas"
dev="$kit/mynas/device/macbook-air"
mkdir -p "$dev" "$kit/mynas/templates/macos"
cp "$src/templates/macos/excludes.txt" "$kit/mynas/templates/macos/"
cp "$src/device/mac-mini/excludes.txt" "$dev/"
cp dist/mynas-0.1.19-macos-arm64.tar.gz{,.sha256} "$kit/"
```

Write the settings explicitly so none of Bob’s cloud sources carry over.
These retention and logging values match the Mac mini.

```sh
cat > "$kit/mynas/mynas.conf" <<'EOF'
NAS_HOME=home
SOURCES=device/macbook-air
NAS_PRUNE_COUNT=1000
NAS_PRUNE_AGE=3yr
LOG_ENABLED=true
LOG_VERBOSITY=1
EOF

cat > "$dev/config.conf" <<'EOF'
OWNER=alice
NAS_REMOTE=nas-alice:
SOURCE_PATH=~
EXCLUDE_TEMPLATE=macos
EOF
```

Review both copied exclusion files. Bob skips **Pictures, Movies,
Music, Library and Nextcloud**. Remove the rules for folders Alice wants
to keep. Check that the combined rules exclude rclone credentials and
SSH keys, including any custom key names.

```sh
printf '\n/.ssh/**\n/.config/rclone/**\n' >> "$dev/excludes.txt"
nano "$dev/excludes.txt"
nano "$kit/mynas/templates/macos/excludes.txt"
```

## 2. Create Alice’s own rclone file on the mini

Use the explicit file on **every** setup command. Running plain
`rclone config` here opens Bob’s remotes.

```sh
rclone --config "$kit/rclone.conf" config
rclone --config "$kit/rclone.conf" listremotes --long
```

Choose `n`, name the remote `nas-alice`, and choose [SFTP](https://rclone.org/sftp/).
Use the NAS host, port and Alice’s own NAS login. For key authentication,
set `key_file` to the path of **her key on the Air**, for example
`~/.ssh/id_ed25519`. For an encrypted OpenSSH key use the SSH agent.
Set `known_hosts_file` to `~/.ssh/known_hosts` in advanced settings.
Save and quit with `q`.
The listing should show `nas-alice:` and only her intended remotes.

The file stores paths to SSH files. Alice needs her own private key
on the Air and its public key authorized on the NAS. Never copy Bob’s
private key. The SFTP login determines whose home folder is used.

### Optional cloud accounts

A device backup needs no cloud tokens. To add clouds now, reopen the same
setup command and have Alice sign in to **her** accounts on the mini.

| Remote name | Setup |
| --- | --- |
| `google-drive-alice` | [Drive](https://rclone.org/drive/), choose `drive.readonly` for backup |
| `microsoft-onedrive-alice` | [OneDrive](https://rclone.org/onedrive/), select her drive |
| `nextcloud-alice` | [WebDAV](RCLONE.md#nextcloud), her URL and app password |

[Copying an authorized rclone file](https://rclone.org/remote_setup/#configuring-by-copying-the-config-file)
carries the saved tokens. Redacted output cannot be used for setup.
Keep the installed file [writable by Alice](https://rclone.org/docs/#config)
so refreshed tokens can be saved. If authorization expires, reconnect
using her current file. An old copy can contain stale tokens.

## 3. Transfer and install on the Air

Transfer the following four items from `$kit` privately, for example in
a folder named `mynas-alice` on an encrypted USB drive.

- `mynas/`
- `rclone.conf` containing only Alice’s remotes
- `mynas-0.1.19-macos-arm64.tar.gz` and its `.sha256` file

Keep the staging folder outside both home backups. It contains
credentials. Never commit it, email it or paste its contents into chat.
Remove temporary copies after verification.

On the Air, sign in as Alice. Open Terminal and set `kit` to the transferred folder.
This example assumes the usual config paths and a fresh installation.
**Stop if any destination already exists.** The following lines should
print only the checksum result. Investigate any other output before installing.

```sh
kit="/Volumes/Transfer/mynas-alice"
cd "$kit"
printenv XDG_CONFIG_HOME RCLONE_CONFIG || true
for path_to_check in ~/.config/mynas ~/.config/rclone/rclone.conf \
    ~/.local/share/mynas/0.1.19 ~/.local/bin/mynas-rs
do
    if [ -e "$path_to_check" ] || [ -L "$path_to_check" ]; then
        echo "Already exists: $path_to_check"
    fi
done
shasum -a 256 -c mynas-0.1.19-macos-arm64.tar.gz.sha256
```

Continue only if the checksum says `OK` and there are no existing paths
or overrides. Keep existing files and merge settings deliberately.

```sh
umask 077
mkdir -p ~/.local/bin ~/.local/share/mynas ~/.config ~/.config/rclone
mkdir ~/.local/share/mynas/0.1.19
tar -xzf mynas-0.1.19-macos-arm64.tar.gz --strip-components 1 \
    -C ~/.local/share/mynas/0.1.19
ln -s ../share/mynas/0.1.19/mynas ~/.local/bin/mynas-rs
mkdir ~/.config/mynas
cp -Rn mynas/. ~/.config/mynas/
cp -n rclone.conf ~/.config/rclone/rclone.conf
chmod 600 ~/.config/rclone/rclone.conf
```

## 4. Check before the first sync

From the Air, use `sftp alice@YOUR-NAS-HOST` with the actual host and
login. Verify the host fingerprint with the NAS administrator before
accepting it. Run `pwd`, `ls home` and `bye`. Confirm that this
relative path points to Alice’s writable home. If it resolves elsewhere,
stop and check the [NAS layout](RCLONE.md#nas-over-sftp).

```sh
cd ~
~/.local/bin/mynas-rs --version
~/.local/bin/mynas-rs check
~/.local/bin/mynas-rs list
~/.local/bin/mynas-rs backup --dry-run --source device/macbook-air
```

Expect only `device/macbook-air`, Alice’s home as input, both exclusion
files and `nas-alice:home/backups/device/macbook-air/current`.
These checks are local. They cannot verify credentials or write access.
The printed `rclone sync` command would write data if executed.

**First real backup.** Sync can replace or remove files from `current/`
and prune versions older than three years or beyond the newest 1,000.

```sh
~/.local/bin/mynas-rs backup --source device/macbook-air
~/.local/bin/mynas-rs backup list --source device/macbook-air
```

Check a known file on the NAS. An initial backup can have no older versions.

## 5. Enable a cloud source when ready

For each cloud, follow [the cloud setup steps](RCLONE.md#add-a-cloud-backup-to-mynas).
For example, create `~/.config/mynas/cloud/nextcloud-alice/config.conf`
with these values and an `excludes.txt` beside it.

```ini
OWNER=alice
NAS_REMOTE=nas-alice:
SOURCE_REMOTE=nextcloud-alice:
```

Edit the existing line in `~/.config/mynas/mynas.conf` to read
`SOURCES=device/macbook-air,cloud/nextcloud-alice`. Check and preview
that source before syncing. Only one machine should run each cloud backup.

## Google Drive duplicates

[Google Drive](https://developers.google.com/workspace/drive/api/reference/rest/v3/files)
can store two files or folders with the same name in one folder. Each has
its own ID. Both would land at the same path on the NAS.

If you see `Duplicate object found in source - ignoring`, rclone skipped
an entry. The backup can still say `ok`. A skipped folder may contain
files that never reached the NAS.

### List without changing Drive

Run this on **Bob’s mini** with his regular rclone config. The
standalone `mynas-rs` executable does not include a `dedupe` command.

```sh
rclone dedupe --dedupe-mode list --log-level ERROR google-drive-bob: | grep duplicates
```

For sizes, modification times and hashes where available, run the full
report. Use this version to check for errors too.

```sh
rclone dedupe --dedupe-mode list google-drive-bob:
```

For example, `Documents/invoice.pdf: 3 duplicates` means **three files
in total**. A sync can keep one at that path and skip two. The contents
may differ.

**Keep `--dedupe-mode list`.** Plain [`rclone dedupe`](https://rclone.org/commands/rclone_dedupe/)
can merge folders and delete identical files without asking. Even
`--dedupe-mode rename` can do that before renaming the remaining files.

### Keep both copies and verify the backup

1. Wait for any running Drive backup to finish. Open
   [My Drive](https://drive.google.com/drive/my-drive) as Bob.
2. Start with any `duplicates of this directory` entries. Open the parent
   folder and give each same-name folder a distinct name. Rerun the full
   report. Separating the folders may resolve file conflicts too.
3. Open the remaining files and compare their contents. Keep one name
   unchanged and rename the others, for example `invoice-2.pdf`.
   Leave everything in Drive until you have verified the backup.
4. Rerun the full report. Check that it finishes without errors and the
   affected paths are clear. Then back up just this source.

```sh
mynas-rs backup --source cloud/google-drive-bob
```

Check the [new log entries](README.md#watch-a-backup) for duplicate
notices. Open the renamed files and check both folders on the NAS under
`nas-bob:home/backups/cloud/google-drive-bob/current/`.
