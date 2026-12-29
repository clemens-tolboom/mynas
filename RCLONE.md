# rclone in a nutshell

A **remote** is rclone's name for a saved connection. Think of it as a
bookmark for an account. You choose the name. For example, clicking
`nextcloud-alex` opens Alex's files on Nextcloud.

## Test your Nextcloud connection

The only goal here is to see a folder you recognize. Browsing the list
leaves your files in place and won't start a backup.

- [ ] Open the [rclone GUI](https://rclone.org/gui/). If it isn't running,
      run `rclone gui` in a new terminal and leave that terminal open.
- [ ] In the browser, click **Remotes**. This lists your saved connections.
- [ ] Click the name you gave your Nextcloud account, such as `nextcloud-alex`.
- [ ] In **Explorer**, look for a folder you know and click it. Do the
      names inside match what you see in Nextcloud **Files**?

```text
Your computer                                Nextcloud
┌─────────────────┐                          ┌──────────────┐
│ rclone Explorer │ ── asks for names ─────► │ Your account │
│                 │ ◄── returns the list ─── │              │
└─────────────────┘                          └──────────────┘
```

**If the names match, the test passed.** rclone can list that folder.
You can stop here.

If the list looks wrong or unexpectedly empty, check the account and
folder in Nextcloud **Files**. If Explorer shows an error, keep the error
text for troubleshooting. Keep the GUI login link private.

## What happens later during a backup

When you start a backup, mynas tells rclone where to read files and where
to put the copies. The arrows show which way the files travel.

```text
Device backup
  Documents ──────────► rclone ───────────► NAS
  (local folder)        (your computer)     (nas-alex)

Cloud backup
  Nextcloud ──────────► rclone ───────────► NAS
  (nextcloud-alex)      (your computer)     (nas-alex)
```

Your computer can read its own Documents folder directly. A device
backup needs one saved connection for the NAS. A cloud backup uses two,
one for Nextcloud and one for the NAS.

## How the names fit into mynas

| What Alex backs up | mynas reads from | mynas writes through |
| --- | --- | --- |
| Laptop documents | `SOURCE_PATH=~/Documents` | `NAS_REMOTE=nas-alex:` |
| Nextcloud files | `SOURCE_REMOTE=nextcloud-alex:` | `NAS_REMOTE=nas-alex:` |
| Google Drive files | `SOURCE_REMOTE=gdrive-alex:` | `NAS_REMOTE=nas-alex:` |

- Google trotles default client_id. See https://rclone.org/drive/#making-your-own-client-id

## Name the connections

An easy naming scheme is **service-person**. Alex can reuse `nas-alex` for all
three backups. Sam's accounts could be `nas-sam` and `gdrive-sam`. For a
second login on the same service, try `nextcloud-alex-work`.

- At the rclone name prompt, type `nas-alex` **without a colon**.
- In mynas, write `NAS_REMOTE=nas-alex:` **with a colon**. Both remote
  settings take just the name and colon. Keep folder paths separate.
- `device/laptop-docs` and `cloud/nextcloud-alex` are mynas source names.
  They determine the backup folders on the NAS. You can keep existing
  rclone names even if the source folders have different names.

## Inspect or add remotes

| Command | What it does |
| --- | --- |
| `rclone listremotes --long` | List remote names and connection types |
| `rclone config file` | Show where rclone stores its settings |
| `rclone config redacted nas-alex` | Inspect one remote with sensitive fields masked |
| `rclone config redacted` | Inspect all remotes with the same masking |
| `rclone config` | Open the interactive setup menu |

**Review [redacted output](https://rclone.org/commands/rclone_config_redacted/)
before sharing it.** Names, URLs, paths and other private details can remain
visible. Keep passwords, tokens and SSH keys out of mynas configuration files.

In [`rclone config`](https://rclone.org/commands/rclone_config/), choose
`n` for a new remote. Enter a name, then type the storage type shown below.
Confirm the settings to save. Repeat for each login and press `q` to quit.

### NAS over SFTP

1. Name the remote `nas-alex` and choose [`sftp`](https://rclone.org/sftp/).
2. Enter the NAS host, login and SFTP port. Use the SSH agent or provide
   the path to the appropriate private key in `key_file`.
3. In advanced settings, set `known_hosts_file` to the file containing
   the verified host key for your NAS, typically `~/.ssh/known_hosts`.

Check where this login starts and whether you can list the account folder.

```sh
rclone lsd nas-alex:
rclone lsd nas-alex:home
```

With `NAS_HOME=home`, mynas uses `nas-alex:home`. The NAS resolves
`home` for the user signed in through that SFTP remote.
Check that you see the intended user's folders before syncing.
[`lsd`](https://rclone.org/commands/rclone_lsd/) lists subfolders only.
An empty result can be normal. It doesn't test write access.

For a device backup, [continue with the local files](README.md#2-create-three-local-files).

### Nextcloud

1. In Nextcloud, copy your personal [WebDAV URL](https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html)
   from **Files → Files settings → WebDAV**. It looks like
   `https://cloud.example.org/remote.php/dav/files/alex/`.
2. Under **Personal settings → Security**, create an app password and
   confirm with your usual Nextcloud password. Copy the generated password
   while it's visible. If the [dialog closes without showing a password](https://github.com/nextcloud/server/issues/60626),
   try signing in again in a private window or another browser.
3. Name the remote `nextcloud-alex`, choose [`webdav`](https://rclone.org/webdav/),
   paste the URL and select `nextcloud` as the vendor. Enter your username
   and the app password. Leave the bearer token empty.
4. [Test the connection in Explorer](#test-your-nextcloud-connection).
   The terminal equivalent for listing folders is `rclone lsd nextcloud-alex:`.

### Google Drive

Name the remote `gdrive-alex`, choose [`drive`](https://rclone.org/drive/)
and select the read-only scope `drive.readonly`. Sign in with the intended
Google account in the browser. Check it with `rclone lsd gdrive-alex:`.

### Find recent pictures on the NAS

Start with OneDrive's **`Pictures/Camera Roll`**. The spelling is `Camera`.
Bob’s example paths use the Mac mini’s mounted NAS share. Substitute your
backup IDs, then open the folders in Finder with **Go → Go to Folder**.

| Source | Folder on the mounted NAS |
|---|---|
| OneDrive | `/Volumes/home/backups/cloud/microsoft-onedrive-bob/current/Pictures/Camera Roll` |
| Google Drive | `/Volumes/home/backups/cloud/google-drive-bob/current/Google Photos` |

During the 2026-12-29 backup, the latest JPG, HEIC or PNG modification date
in Camera Roll was 2021-08-25. Google Photos had year folders from 2009
through 2019. Here `current/` means the latest mirror. Check a known recent
phone photo by filename before assuming recent pictures are covered.

[Google stopped automatically syncing Photos and Drive in July 2019](https://blog.google/products-and-platforms/products/photos/simplifying-google-photos-and-google-drive/).
The Drive backup includes files under that older folder. To archive newer
items held only in Google Photos, select Google Photos in
[Google Takeout](https://takeout.google.com/) and follow the
[tank ingest guidance](TANK.md#cloud-photos).

### OneDrive photos

**A successful Files backup does not verify the [Photos gallery](https://onedrive.live.com/photos?photosData=%2Fphotos).**
The [rclone OneDrive backend](https://rclone.org/onedrive/) lists drive
paths. It has no documented gallery remote. The `photosData` part of
the web address does not give rclone a folder to sync.

For a photo visible only in Gallery, select it there and choose
[Download](https://support.microsoft.com/en-us/onedrive/download-files-and-folders-from-onedrive-or-sharepoint).
Export in dated batches to a separate folder. Keep the originals and
back up that folder as a device source with its own backup ID. Verify
the exported items on the NAS before counting them as protected.
Keep manual exports outside `current/` because the next sync can remove
files missing from its source.

For **Files**, use the drive root, for example `SOURCE_REMOTE=onedrive-alex:`.
Check folders such as `current/Pictures/Camera Roll` or
`current/Pictures/Samsung Gallery` on the NAS. Matching dates or image
counts alone cannot establish that these are the same photos as in Gallery.

To check a folder, substitute the actual remote names, backup ID and
folder path below. The first command lists folders. The second
[checks](https://rclone.org/commands/rclone_check/) that each source
file has a matching path and size on the NAS. Both are read-only.

```sh
rclone lsf onedrive-alex:Pictures --dirs-only
rclone check "onedrive-alex:Pictures/Camera Roll" \
  "nas-alex:home/backups/cloud/onedrive-alex/current/Pictures/Camera Roll" \
  --one-way --size-only
```

If you can locate the photo in **Files**, check the account and review
`excludes.txt`. A rule like
`/Personal Vault/**` skips everything in that folder. For photos still
on the phone, check [OneDrive camera backup](https://support.microsoft.com/en-us/onedrive/automatically-save-photos-videos-with-onedrive)
and whether the upload finished.

#### Find recent photos in Alice's OneDrive and check the NAS copy

Replace Alice’s remote, NAS username and backup ID with your own.
Run these read-only commands in the same terminal. Start at the drive
root, then look inside Pictures. The last command searches the whole
drive for files modified in the past 48 hours, including uploads outside
Camera Roll.

```sh
rclone lsd microsoft-onedrive-alice:
rclone lsd microsoft-onedrive-alice:Pictures
rclone lsl microsoft-onedrive-alice: --max-age 48h
```

`lsd` shows folders only. An empty listing can still mean there are
hundreds of photos directly in that folder. Use `lsl` to see files,
including those in subfolders. The date is the file's modification time.
A newly uploaded older photo can fall outside the 48-hour window.

Quote the whole path and leave the space in `Camera Roll` unescaped.
Inside double quotes, `Camera\ Roll` passes a literal backslash.

```sh
camera="microsoft-onedrive-alice:Pictures/Camera Roll"
mirror="/Volumes/homes/alice/backups/cloud/microsoft-onedrive-alice/current"
nas_camera="$mirror/Pictures/Camera Roll"

rclone lsl "$camera"
ls -l "$mirror/Pictures"
ls -l "$nas_camera"
```

With the Mac's `homes` share mounted, compare recursive file counts and
total bytes on both sides. Using `rclone size` for both avoids counting
the `ls -l` header and directories as files.

```sh
rclone size "$camera"
rclone size "$nas_camera"
```

After the backup finishes, check that each OneDrive file has a matching
relative path and size on the NAS. Equal totals alone can hide missing
files. This check ignores extra NAS files and does not compare contents.

```sh
rclone check "$camera" "$nas_camera" --one-way --size-only
```

## Add a cloud backup to mynas

To extend the [first backup](README.md#set-up-your-first-backup) with
Nextcloud, create its folder and an empty exclusion list. This includes
**everything the remote can see**. Add patterns to `excludes.txt` before
the first backup if you want to skip any folders.

```sh
mkdir -p ~/.config/mynas/cloud/nextcloud-alex
touch ~/.config/mynas/cloud/nextcloud-alex/excludes.txt
```

Save these lines in `~/.config/mynas/cloud/nextcloud-alex/config.conf`.

```ini
OWNER=alex
NAS_REMOTE=nas-alex:
SOURCE_REMOTE=nextcloud-alex:
```

Run `pixi run mynas list` from the project folder. You should see
`cloud/nextcloud-alex (inactive)` until you enable it.

Edit the existing `SOURCES` setting in `~/.config/mynas/mynas.conf` to
include the new source. Keep any other entries you still want to run.

```ini
SOURCES=
    device/laptop-docs
    cloud/nextcloud-alex
```

From the project folder, check the settings and preview just the new source.

```sh
pixi run mynas check
pixi run mynas backup --source cloud/nextcloud-alex --dry-run
```

The preview should read from `nextcloud-alex:` and write to
`nas-alex:home/backups/cloud/nextcloud-alex/current`. Once you've
verified both accounts, omit `--dry-run` to back up the cloud files.
