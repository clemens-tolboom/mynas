# Moving mynas to Rust

- Follow [pixi skills](skills/pixi.md) for tooling and project tasks.
- Use `./scratch/rust/` for rust experiments and temporary test data.

**Status** — `pixi run mynas` and `pixi run mynas-rs` run the full Rust CLI.
Use `pixi run mynas-py` for the Python fallback. Desktop release testing
is in progress.

## Try the local commands

Run these from the checkout with Pixi and Rust installed. The local-only
task works without Go or a librclone archive.

```sh
pixi run mynas-rs-local check
pixi run mynas-rs-local list
pixi run mynas-rs-local summary --list
pixi run mynas-rs-local backup --all --dry-run
pixi run mynas-rs-local --config config/dist.mynas.conf backup --dry-run --source device/mac-mini
```

Bare `backup` lists IDs. For each source, `mynas-core` reads the local clock
and uses [Jiff](https://docs.rs/jiff/) to format the version folder name
as `YYYYMMDD-HHMMSS`, matching Python.
If the system time zone cannot be determined, the preview reports an error.
The CLI prints shell-quoted commands and leaves logs and the NAS untouched.
Pasting the printed commands into a shell would run real syncs.

Run `pixi run check-parity` to compare Python and Rust against the same
temporary home directories. The tests compare exit codes and both output
streams, normalize timestamps and verify that files stay unchanged.

## Build the standalone CLI

Run `pixi run build` on x86-64 Linux or Apple silicon macOS. Pixi runs
`build-librclone` automatically, then builds the optimized executable at
`target/release/mynas`. For the macOS archive and Finder preview app,
use `pixi run package-macos`.

## Build librclone

The full Rust CLI links rclone into the executable. Build the library
on each machine you compile on. From the repository root, run these
commands in order if you already have the tools installed.

```sh
pixi run build-librclone
pixi run mynas-rs --version
pixi run librclone-version
pixi run check-rust
```

The first build needs internet access. Pixi supplies Python and Go in
the `librclone` environment. The two version commands show the Rust
package versions and rclone pin, then verify the linked library against
that pin. After editing only Rust, repeat just `pixi run check-rust`.
It runs rustfmt, Clippy and the tests. Look for `test local_rpc ... ok`.
This test runs locally without a configured backup. `pixi run check`
covers Python only.

### Set up a new machine

Install [Pixi](https://pixi.sh/latest/installation/) and the stable
[Rust toolchain](https://rustup.rs/). You also need a native compiler.

- **Apple silicon macOS** — Run `uname -m` to confirm `arm64`.
  Check `xcode-select -p` and `/usr/bin/cc --version` for Apple's tools
  and Apple Clang. If missing, run `xcode-select --install` and finish
  the installer. The Command Line Tools are enough.
- **x86-64 Linux** — Check that `uname -m` reports `x86_64`. Install
  your distribution's C and C++ build tools, such as `build-essential`
  on Debian or Ubuntu.

Open a new terminal and check the tools.

```sh
pixi --version
rustup show active-toolchain
rustc --version
cargo --version
cargo fmt --version
cargo clippy --version
cc --version
c++ --version
```

If needed, run `rustup component add rustfmt clippy`. Return to the
folder containing `pixi.toml` and `Cargo.toml` and run the
[build commands](#build-librclone).

### Troubleshoot the build

- **Go is missing from your shell.** Check Pixi's copy with
  `pixi run -e librclone go version`.
- **Cargo asks you to build librclone first.** Run
  `pixi run build-librclone` again. The standalone `rclone version`
  command only checks the separate executable. See the
  [build files and cache](crates/mynas-core/README.md#build-files-and-cache)
  for the expected output and when to rebuild.
- **cgo cannot find the C compiler on macOS.** If the error names
  `arm64-apple-darwin20.0.0-clang`, check `xcrun --find clang` and
  `/usr/bin/clang --version`. The build defaults to `cc` and `c++`
  unless your environment overrides them. To select Apple Clang for
  one invocation, run the command below. It leaves cached builds intact.

```sh
CC=/usr/bin/clang CXX=/usr/bin/clang++ pixi run build-librclone
```

## Run a Rust backup

[Build librclone once](#build-librclone), then use `mynas-rs` for the full CLI.
It supports the same local commands. `--config` selects the mynas file.
Remotes come from the usual rclone configuration or the file named by
`RCLONE_CONFIG`. Replace `device/mac-mini` with an ID from your own list.

```sh
pixi run mynas-rs check
pixi run mynas-rs backup --dry-run --source device/mac-mini
```

**The following sync changes the mirror and prunes history.** Check the
destination and retention settings first. Use `backup --all` to run every
configured source in order, or select one as shown here.

```sh
pixi run mynas-rs backup --source device/mac-mini
```

To inspect history without syncing, run either command below. Omit
`--source` to inspect all configured sources.

```sh
pixi run mynas-rs backup list --source device/mac-mini
pixi run mynas-rs backup search Documents/notes.txt --source device/mac-mini
```

See [Watch a backup](README.md#watch-a-backup) for the shared verbosity
levels. Rust sets librclone's `main.LogLevel` through `options/set` before
processing sources. A [Go logging hook](crates/mynas-core/librclone/logging.go)
filters raw RPC requests and replies, reports sync statistics every minute
and at completion, and copies diagnostics to the open log when enabled.
The hook uses Unix file descriptors on macOS and Linux.

## Migration goal

Build a shared Rust library and a small CLI in this repository. The goal is
to install a versioned `mynas` executable on each desktop without cloning the
repository into `~/lib/mynas/` or installing Python and Pixi there. Existing
configuration and NAS history should work unchanged.

## What belongs in mynas?

rclone handles connections, credentials, transfers, filters and verification.
Its [backup directory option](https://rclone.org/docs/#backup-dir-string)
preserves files that a sync replaces or deletes.

mynas decides which sources to run, where each owner's files go, which
exclusions apply and how long to keep older versions. A configurator could
prepare those settings. The core chooses the timestamp for each sync.
The runner checks the result and prunes only after success.

**The NAS is passive storage.** Each device manages the history of the
sources it runs. Assign each cloud source to one machine at a time. Two
clients writing to the same destination could interfere with each other.

Rust makes desktop distribution simpler and lets a future Android app reuse
the backup rules. The cost is maintaining builds for each target and an
Android integration. Expect transfer speed to depend mostly on rclone,
the network and storage.

## One repository, two Rust crates

Keep the specification, fixtures and release history together. Leave the
Python files in place while both implementations are in use.

| Path | Purpose |
| --- | --- |
| `pixi.toml`, `pixi.lock` | Development tools and project tasks |
| `Cargo.toml`, `Cargo.lock` | Root [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) and shared Rust dependency versions |
| `crates/mynas-core/` | Configuration, validation, backup plans, execution, retention and history search |
| `crates/mynas-cli/` | Arguments, terminal output and exit codes |
| `src/mynas/`, `tests/` | Working Python implementation and its tests |
| `config/` | Existing examples and OS exclusion templates |
| `fixtures/` | Shared test inputs and expected results |
| `./scratch/rust/` | Ignored local experiments, librclone builds and disposable test data |
| `android/` | Future app, storage permissions and native bindings |

Keep planning separate from execution inside `mynas-core`. Given a source,
its settings and a time, the library should be able to describe a sync
without running it. Given a version listing, it should be able to identify
what would be pruned without deleting anything.

## First milestone — call librclone from mynas-core

Test the [librclone C interface](https://github.com/rclone/rclone/blob/master/librclone/README.md)
on a development machine before porting the CLI. The interface is experimental.
Pin the library version and use the matching C declarations. A source
build needs Go and a compatible C compiler.

### Integration test

Keep the test in `crates/mynas-core/tests/`. Create a fresh directory under
`./scratch/rust/` for each run. The test should work from an empty scratch
directory and clean up only its own files.

1. Use an empty rclone configuration and create a known local file.
   Keep the rclone executable off the test process's search path.
   Run in process without an HTTP server, credentials, network or NAS.
2. Call `core/version` through `RcloneRPC` and verify the pinned version.
3. Call `operations/list` and check that the known file appears.
4. Call an unknown method and verify that Rust returns an error.
   Repeat the listing to confirm the same process can recover.

Record the library version, target and result. The milestone passes on
that target when all four steps succeed.

### C binding rules

- Keep raw pointers and `unsafe` in a private module. Document safety
  assumptions and expose safe Rust functions returning `Result`.
- Call `RcloneInitialize` once per process and `RcloneFinalize` after the
  last call. Keep the library loaded until the process exits.
- Encode [RPC parameters](https://rclone.org/rc/) as UTF-8 JSON. Copy each
  non-null output into Rust-owned memory and free the original exactly
  once with `RcloneFreeString`, including on error paths.
- Check the status separately from JSON decoding. Report the method and
  status without logging credentials or raw requests and responses.

### Packaging decision

Verify filters, version directories and failure handling on disposable
local backups. Check library packaging on each target. The separate
executable remains an option for desktops if embedding proves impractical.

## Run the isolated backups

After [building librclone](#build-librclone), run these from the project root.

```sh
pixi run check-rust
pixi run check-isolated
```

`check-rust` includes the in-process Rust tests. Each run creates private
directories under `scratch/rust/`, clears the child environment and gives
Rust an empty executable search path. The test rclone configuration maps
the NAS and family account to local folders. No credentials are needed.

- The [core test](crates/mynas-core/tests/librclone.rs) checks the mirror,
  empty directories, template and device exclusions, the active log exclusion,
  saved file contents after replacement and deletion, and an unchanged rerun.
- The [isolated test](crates/mynas-cli/tests/isolated/main.rs) runs the
  production CLI with a private `RCLONE_CONFIG`. It lists versions,
  searches history, and checks append-only outcome logging and disabled logging.
  It blocks the first destination with a file and verifies exit code 1.
  With zero versions configured, the failed source keeps its history
  and the next source syncs and removes its dated versions.

`check-isolated` also requires the rclone executable for the Python step.
It runs the same [verbosity cases](crates/mynas-cli/tests/isolated/logging.rs)
through both CLIs, checking terminal and file output on disposable backups.
It runs the two integration tests with an extra [Python round trip](fixtures/interop.py).
Python reads Rust history, updates the shared mirror and saves a version
with a fixed test stamp. Rust finds that version, updates the mirror and
checks the preserved bytes before testing retention.
The tests remove their own temporary directories.

Both checks passed on Apple silicon macOS with librclone v1.76.1.
The Linux build succeeded on 2026-12-28. Results for both checks on Linux
are still unconfirmed. The Linux machine has no backup configured yet.

## How pruning works

After each successful sync, the core runner lists that source's `versions/`
directories. Only valid local timestamps in `YYYYMMDD-HHMMSS` format qualify.
The [planner](crates/mynas-core/src/retention.rs) applies both limits to the
same listing, oldest first. A version expires if it is strictly older than
`NAS_PRUNE_AGE` or outside the newest `NAS_PRUNE_COUNT` versions.
**A count of zero removes every dated version**, including one just created.

The runner purges expired directories and checks the rest for emptiness,
even when both limits are unset. It uses `operations/rmdir` for empty
directories. A failed listing stops pruning for that source. A dry run
prints only the sync command and leaves history untouched.

Run `pixi run check-parity` and `pixi run check-rust` to check Python and
Rust against the same [fixed retention cases](fixtures/retention.json).
Run `pixi run check-isolated` to verify actual removals in disposable storage.

## Development workflow

Use Pixi from the repository root to provide the Python and Rust toolchains.
Let Cargo build the crates, resolve Rust dependencies and run Rust tests.
Commit both lockfiles and regenerate each with its own package manager.

Proposed Pixi tasks during the transition include the following.

| Task | Purpose |
| --- | --- |
| `mynas` | Run the full Rust CLI with librclone |
| `mynas-py` | Run the Python fallback |
| `mynas-rs` | Run the full Rust CLI with librclone |
| `mynas-rs-local` | Check, list or preview without a native archive |
| `check-python`, `check-rust` | Run each implementation's tests and lint checks |
| `check-parity` | Compare behaviour on shared fixtures |
| `check-isolated` | Exercise local transfers and Rust/Python history compatibility |
| `check` | Currently runs Python checks. Run Rust and parity checks separately. |
| `release` | Build versioned desktop packages |

## Migration order

1. **Prove the binding.** Set up the Cargo workspace, `mynas-core` and
   the Pixi tasks needed for the first milestone. Record results separately
   for Apple silicon macOS and x86-64 Linux.
2. **Capture current behaviour.** Use [SPEC.md](SPEC.md) and the Python
   tests to define fixtures for local devices, family cloud accounts,
   missing exclusions and invalid settings. Resolve any disagreement
   between the spec and Python before encoding the expected result.
3. **Port the local commands.** Add `mynas-cli` and implement configuration
   loading, source discovery, validation and dry runs. Compare source order,
   destination paths, exclusions and backup plans with a fixed clock. Bare
   `backup` must only list sources. Dry runs must leave logs and NAS untouched.
4. **Run isolated backups.** Use temporary local storage and a test rclone
   configuration. Verify the mirror, changed and deleted files, logging,
   version listing and search. Simulate a failed sync and confirm later
   sources still run and the CLI reports failure.
5. **Port pruning last.** Compare deletion plans before enabling deletion
   in tests. Cover age and count limits, zero retained versions, empty
   folders and unrelated directory names. A failed sync must never trigger
   pruning for that source.
6. **Test a desktop release.** Install outside the checkout on a clean
   machine. Include the validation template and provide OS exclusions
   without overwriting local edits. Test upgrades and rollback. Add Windows
   builds and verify Windows paths before advertising support.
7. **Switch the default.** Pixi now runs Rust. Verify the desktop
   release separately. Keep the Python fallback available for rollback.
   Retire the Python implementation after the rollout and retain the
   shared fixtures as regression tests.

## Desktop release progress

On Apple silicon macOS the optimized binary ran outside the checkout
with a temporary home, an empty executable search path and default config
locations. It validated settings, previewed a backup, synced twice and
found the earlier file in history. This was a local test on the build
machine. Clean-machine installation, upgrade and rollback remain open.

## Ready to switch?

- [ ] Existing [device and cloud settings](MULTI_DEVICE_CONFIG.md) with
      `config.conf` and `excludes.txt` work without conversion.
- [ ] Both CLIs agree on backup plans, history search, retention, failure
      handling and exit codes for the shared scenarios.
- [x] An isolated backup can be updated by Rust and then by Python using
      the same `current/` and `versions/<stamp>/` directories.
- [ ] The packaged CLI runs from any directory with its documented dependencies.
      Upgrading or rolling back leaves user settings and credentials intact.

## Android follow-up

First test access to phone media and a transfer to an isolated destination.
Repeat the core library test on Android before choosing how to package
librclone. Keep storage permissions and app lifecycle handling in the app.

For [media ingest](TANK.md), preserve the append-only rule. Copy and verify
files in the tank. Never apply mirror sync or version pruning there.
