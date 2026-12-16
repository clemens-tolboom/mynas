# mynas — spec v0.1

Backup tool around rclone. One shared library, thin entry points per device.

## Sources

- 5 machines: this Mac, 2 NUCs, 1 laptop, 1 Home Assistant box
- 2 cloud accounts (pull only)
- 4 phones, of which 2 hold data worth backing up (open, see tracker)

## Owners

More than one owner exists. Each device belongs to an owner.

The owner decides which NAS home the data lands in.

## Destination

- LAN NAS only, no cloud writes
- Path: `<NAS_HOME_PREFIX>/<NAS_ACCOUNT>/backups/device-<DEVICE_MACHINE>`
- One folder per source

## Config

Per device: `~/.config/mynas/mynas.conf`

Keys, all lowercase:

- `DEVICE_OWNER` — the person
- `DEVICE_MACHINE` — this machine
- `NAS_ACCOUNT` — the account used on the NAS
- `NAS_HOME_PREFIX` — the folder holding the accounts' homes

## Reach

A device is "in reach" when the NAS name resolves and answers.

A configured tunnel also counts as in reach.

## Triggers

Per device, configurable:

- `start` — run on reach
- `ask` — prompt if the device is configured that way
- `scheduled` — run when possible, only while in reach

## Verify

rclone's own verification decides pass or fail. Errors surface, never swallowed.

Note: the NAS exposes no md5/sha1, so rclone compares size and time.

## Restore

Manual, through the WebDAV interface. mynas is write-only.

## Shared library

One Python package holds all logic.

Each device gets a thin entry point only.

Later possible: Rust or mobile wrappers, same rules.

## Out of scope for v0.1

- phones
- skip rules
- restore tooling

## v0.1 scope

This Mac only. Linux boxes come next.
