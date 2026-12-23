# TANK.md — video ingest pipeline

## Zones

```
phones ──rclone copy──▶ TANK /tank/<device>/<date>/   (append-only)
                              │ Clemens edits
                              ▼
                        WORKBENCH /work/<project>/     (mutable)
                              │ finished work
                              ▼
                        VAULT  NAS mirror + offsite
```

## Invariants

1. **Tank is append-only.** Phones `copy`, never `sync`.
2. **Never edit in the tank.** Copy to the workbench.
3. **One canonical original.** Don't keep phone + tank + vault copies of every
   clip.
4. **Capacity is monitored.** Alarm at 80%; a full tank blocks ingest.
5. **Checksum on ingest.** Large files truncate silently.
6. **Drain only after vault + offsite confirm.**
7. **Don't back up the phones separately.** The tank is their destination.

## Layout

```
/tank/<device_id>/<YYYY-MM-DD>/
```

Device-keyed, not person-keyed: it is a shared workspace.

## Auth

The tank is shared. Use a shared `tank` account, or `tank-<device>` accounts
with write access to their own subtree. It is not a person repo.

## Commands

```bash
rclone copy /sdcard/DCIM nas:/tank/fairphone6/$(date +%F) --progress
rclone check /sdcard/DCIM nas:/tank/fairphone6/$(date +%F)
```

## Sizing

- 4K60 ≈ 24 GB/hour.
- Three phones can produce hundreds of GB/month.
- Video barely dedups; plan raw capacity, not dedup magic.

## Open

- Phone models, SD cards, GB/month.
- Where processing happens (Mac Mini?).

Related issue: video tank (to be added as `11`).
