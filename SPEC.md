# mylan — spec v0.1

Backup wrapper around rclone. One logical unit, small enough to read.

## Sources

- 5 machines: this Mac, 2 NUCs, 1 laptop, 1 Home Assistant box
- 2 cloud accounts (pull only)
- 4 phones, of which 2 hold data worth backing up (open, see issues)

## Destination

- LAN NAS only, no cloud writes
- Path: `homes/<owner>/backups/device-<id>`
- One folder per source

## Reach

A device is "in reach" when the NAS name resolves and answers.

A configured tunnel also counts as in reach.

## Triggers

Per device, configurable:

- `start` — run on reach
- `ask` — prompt if the device is configured that way
- `scheduled` — run when possible, only while in reach

## Verify

rclone's own verification decides pass or fail.

Errors surface, never swallowed.

Note: the NAS exposes no md5/sha1, so rclone compares size and time.

## Restore

Manual, through the WebDAV interface. mylan is write-only.

## Config

Per device: `~/.config/mylan/`

No shared config across machines.

## Out of scope for v0.1

- phones
- skip rules
- restore tooling

## v0.1 scope

This Mac only. Linux boxes come next.
