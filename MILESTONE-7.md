# Milestone 7 — Make Rust the default

**Proposal for review** · [Rust migration plan](RUST.md#ready-to-switch)
· [Desktop release checks](MILESTONE-6.md)

People should be able to keep using `mynas` with their existing settings,
remotes and backup history. Switch the default only after the packaged
Rust CLI passes the release checks. Keep Python available during rollout.

**Two separate decisions** — when to start using Rust by default, and
when to retire Python. This proposal leaves both decisions open.

## 7a — Decide whether Rust is ready

Record the candidate CLI version, core version, librclone pin and last
working Python release. Their version numbers can remain independent.

| Check | Evidence to review |
| --- | --- |
| Desktop release | Fresh install, upgrade and rollback results from [milestone 6](MILESTONE-6.md) for each target |
| Existing settings | Device and cloud profiles load without conversion, including custom config locations and edited exclusions |
| Backup plans | The same sources, order, destinations, filters and version paths, allowing for different run times |
| History | Both CLIs find the same files in `current/` and `versions/` and preserve earlier file contents |
| Retention | Both select the same dated folders for removal on the [shared cases](fixtures/retention.json) |
| Failures | A failed sync preserves its history, later sources still run and the command returns a failure |
| Logging | Both honor verbosity and file logging settings. Dry runs leave logs and backup storage untouched |

Run the following checks from the checkout. Add the packaged release
check once 6e provides it.

```sh
pixi run check
pixi run check-rust
pixi run check-parity
pixi run check-isolated
```

Compare outcomes against [SPEC.md](SPEC.md). Record any differences that
matter to users or scripts, including exit codes and output formats.

The isolated Rust → Python → Rust round trip has passed on Apple silicon.
It exercises shared history. Clean-machine and Linux results remain open.

## 7b — Prepare a fallback before switching

- [ ] Save the last working Python release and its dependency lockfile.
      Record how to launch it explicitly, including the rclone executable
      it needs. Keep this environment available on the first test machine.
- [ ] Give Python a distinct command during the transition. Verify that
      `--version` identifies the requested implementation from a fresh shell.
- [ ] Rehearse switching back using disposable local remotes. Confirm that
      Python can read history written by the packaged Rust release.

A standalone Rust installation should still work without Python. On a
machine without a Python environment, document how to obtain the fallback
or select a previously verified Rust release.

## 7c — Switch one machine first

Installing a desktop command and changing a Pixi task are separate actions.
The following names are proposed for the transition.

| Command | Today | During rollout |
| --- | --- | --- |
| `mynas` outside the checkout | Depends on the user's PATH | Installed Rust release on opted-in machines |
| `pixi run mynas` | Python | Rust once the default changes in the checkout |
| `pixi run mynas-rs` | Rust | Keep as an explicit Rust command |
| `pixi run mynas-py` | Proposed | Explicit Python fallback in the checkout |

1. Wait for any running backup to finish. Record which executable is
   active and how to restore it. Check any jobs that use an absolute path.
2. Run `--version`, `check`, `list` and a dry run for one familiar source.
   Compare the destination, filters and retention settings before syncing.
3. On the first planned backup, run that source once. Inspect its log,
   mirror and saved versions. Verify a known file with `backup search`.
4. Review the result before switching additional devices or the Pixi task.
   Update the installation guide, command examples and release notes.

Keep a single writer for each destination. Never run both implementations
against the same live source to compare their behavior.

**For review** — Should the checkout switch after the first successful
desktop rollout, or wait until both macOS and Linux have passed?

## 7d — Roll back if needed

Pause further runs if a destination, exclusion, deletion or exit status
differs unexpectedly. Preserve the logs and record the affected versions.

- [ ] Restore the previous executable link or select the Python fallback.
      Check `--version` and verify the source and destination with a dry run.
- [ ] Inspect the mirror and history before the next write. Switching back
      changes future runs. It cannot undo a completed sync or pruning.
- [ ] Reproduce the problem with disposable data and add a regression test
      before resuming the rollout.

## 7e — Retire Python separately

**For review** — What evidence should end the fallback period? A proposed
minimum is a verified backup and recovery of a known file on each supported
platform, with no unresolved differences that could affect stored data.

After that review, archive the Python release and recovery instructions.
Move shared behavior checks into tests that can run with Rust alone.
Keep the fixtures, expected outcomes and cases found during rollout.
Remove the Python backup implementation and temporary command aliases in
a separate change. Review Python-based build and test tools independently.

**Done** when the documented `mynas` command runs Rust on supported
desktops, the upgrade and recovery instructions have been exercised,
and the regression suite no longer depends on the Python backup CLI.
