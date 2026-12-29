# TANK.md — media ingest

MyNas handles the media tank too.

## 3-step backup

1. **Devices → NAS**. Devices dump media into the tank. Phones and cameras
   `rclone copy` into `/tank/`. Existing `mynas backup` mirrors/syncs other
   sources to NAS `backups/`.
2. **NAS**. The NAS holds the tank and the `current/` + `versions/` mirrors.
   This is the working home for backups.
3. **NAS → offsite**. The NAS is copied offsite (external backup). Offsite
   covers both `/tank/` and `backups/`.

## Zones

```text
devices ──rclone copy──▶ TANK  NAS:/tank/<device_id>/<YYYY-MM-DD>/  (append-only)
                              │ copy to work on
                              ▼
                        WORKBENCH /work/<project>/                (mutable)
                              │ finished work
                              ▼
                        VAULT  NAS backups + offsite copy
```

## Invariants

1. **Tank is append-only.** Use `copy`, never `sync`.
2. **Never edit in the tank.** Copy to the workbench first.
3. **One canonical original.** Don't keep phone + cloud + tank copies of the
   same media. Exclude cloud photo folders from cloud backups when the tank
   (or another path) is the source of truth.
4. **Capacity is monitored.** Alarm at 80%; a full tank blocks ingest.
5. **Verify on ingest.** Large files can truncate silently.
6. **Drain only after offsite confirm.** Offsite is the safety copy; draining
   is a capacity decision.

## Layout

```text
/tank/<device_id>/<YYYY-MM-DD>/
```

Use device IDs like `<owner>-<machine>` (same style as backups). Device-keyed,
not person-keyed: the tank is shared workspace.

## Cloud photos

When looking for recent originals, check OneDrive's `Pictures/Camera Roll`
under `backups/cloud/microsoft-onedrive-clemens/current/` first. The Google
Drive mirror also has `current/Google Photos/`, with years 2009–2019 at the
last inspection. See [the mounted paths and coverage notes](RCLONE.md#find-recent-pictures-on-the-nas).

For missing pictures, use the phone originals or a
[Google Photos export](https://support.google.com/accounts/answer/3024190).
Extract exports outside the mirrors. Keep the metadata files with the media.

1. Compare the batch with existing tank originals to avoid duplicates.
2. Use `rclone copy --immutable` into a fresh dated folder under
   `/tank/<device_id>/`. Investigate conflicting files before continuing.
   Never sync a cloud mirror into the tank. Deleting a cloud photo must
   leave the tank original intact.
3. Verify the tank copy and its offsite backup before excluding any cloud
   folder. Only exclude a folder if all its originals are preserved and
   future photos have a separate ingest path.

Examples for cloud `excludes.txt`:

```text
/Google Photos/**
/Camera Roll/**
/Pictures/Camera Roll/**
```

Pick the pattern that matches the actual remote. Check with
`rclone lsd <remote>:` before excluding.

## Commands

```bash
rclone copy /sdcard/DCIM nas:/tank/clemens-phone/$(date +%F) --immutable --progress
rclone check /sdcard/DCIM nas:/tank/clemens-phone/$(date +%F) --size-only
```

Over plain SFTP, `rclone check` cannot use server-side hashes; use
`--size-only` or keep a local hash manifest for stronger verification.

## SFTP / NAS notes

- SFTP resolves paths from the login's starting folder. Verify the tank path
  with `rclone lsd` before the first copy.
- `rclone about` may not work on plain SFTP. Capacity alarms may need a
  NAS-side check (DSM quota/report or a local `df` over SSH).

## Sizing

- 4K60 ≈ 24 GB/hour.
- Three phones can produce hundreds of GB/month.
- Video barely dedups; plan raw capacity.

## Open

- Phone models, SD cards, GB/month.
- Where processing happens (Mac Mini?).
- NAS account model for tank writes (shared `tank` or per-device).
- Exact OneDrive/Google Photos folder names per account.
