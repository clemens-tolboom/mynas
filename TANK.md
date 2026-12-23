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

Google Drive and OneDrive may already contain phone photos. If a phone also
dumps into the tank, exclude those folders from the cloud source so MyNas does
not store the same media again.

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
rclone copy /sdcard/DCIM nas:/tank/clemens-phone/$(date +%F) --progress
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
