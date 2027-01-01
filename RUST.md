# Building and testing mynas

- Follow [pixi skills](skills/pixi.md) for tooling and project tasks.
- Use `./scratch/rust/` for rust experiments and temporary test data.

Use `pixi run mynas` from the checkout or `./dist/mynas` after a build.
The standalone executable uses the existing config and backup history.

## Try the local commands

Run these from the checkout with Pixi and Rust installed. The local-only
task works without Go or a librclone archive.

```sh
pixi run mynas-local check
pixi run mynas-local list
pixi run mynas-local summary --list
pixi run mynas-local backup --all --dry-run
pixi run mynas-local --config config/dist.mynas.conf backup --dry-run --source device/mac-mini
```

Bare `backup` lists IDs. For each source, `mynas-core` reads the local clock
and uses [Jiff](https://docs.rs/jiff/) to format the version folder name
as `YYYYMMDD-HHMMSS`.
If the system time zone cannot be determined, the preview reports an error.
The CLI prints shell-quoted commands and leaves logs and the NAS untouched.
Pasting the printed commands into a shell would run real syncs.

Run `pixi run test --test local` to check [local commands](crates/mynas-cli/tests/local.rs)
against disposable settings and log history. The tests verify exit codes,
output, backup destinations and that local commands leave files unchanged.

## Build the standalone CLI

Run `pixi run build` on x86-64 Linux or Apple silicon macOS. Pixi runs
`build-librclone` automatically, then builds the optimized executable at
`dist/mynas`. For the [macOS CLI archive](macos/cli/README.md) and
[Finder app](macos/app/README.md), use `pixi run package-macos`.

On a Mac with a desktop session, run `pixi run test-gui` to check the
report buttons. It briefly brings a test window to the foreground, checks
startup focus, then clicks each report twice to verify selection, focus
and refresh. It uses dummy reports and cannot launch backups. Leave the
window in front until it closes. This test runs separately from `pixi run check`.

## Build librclone

The full Rust CLI links rclone into the executable. Build the library
on each machine you compile on. From the repository root, run these
commands in order if you already have the tools installed.

```sh
pixi run build-librclone
pixi run mynas --version
pixi run librclone-version
pixi run check-rust
```

The first build needs internet access. Pixi supplies Python and Go in
the `librclone` environment. The two version commands show the Rust
package versions and rclone pin, then verify the linked library against
that pin. After editing only Rust, repeat just `pixi run check-rust`.
It runs rustfmt, Clippy and the tests. Look for `test local_rpc ... ok`.
This test runs locally without a configured backup. `pixi run check`
also checks the Python development scripts.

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

[Build librclone once](#build-librclone), then use `mynas` for the full CLI.
It supports the same local commands. `--config` selects the mynas file.
Remotes come from the usual rclone configuration or the file named by
`RCLONE_CONFIG`. Replace `device/mac-mini` with an ID from your own list.

```sh
pixi run mynas check
pixi run mynas backup --dry-run --source device/mac-mini
```

**The following sync changes the mirror and prunes history.** Check the
destination and retention settings first. Use `backup --all` to run every
configured source in order, or select one as shown here.

```sh
pixi run mynas backup --source device/mac-mini
```

To inspect history without syncing, run either command below. Omit
`--source` to inspect all configured sources.

```sh
pixi run mynas backup list --source device/mac-mini
pixi run mynas backup search Documents/notes.txt --source device/mac-mini
```

See [Watch a backup](README.md#watch-a-backup) for the shared verbosity
levels. Rust sets librclone's `main.LogLevel` through `options/set` before
processing sources. A [Go logging hook](crates/mynas-core/librclone/logging.go)
filters raw RPC requests and replies, reports sync statistics every minute
and at completion, and copies diagnostics to the open log when enabled.
The hook uses Unix file descriptors on macOS and Linux.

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

| Path | Purpose |
| --- | --- |
| `pixi.toml`, `pixi.lock` | Development tools and project tasks |
| `Cargo.toml`, `Cargo.lock` | Root [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) and shared Rust dependency versions |
| `crates/mynas-core/` | Configuration, validation, backup plans, execution, retention and history search |
| `crates/mynas-cli/` | Arguments, terminal output and exit codes |
| `bin/` | Python helpers for building, packaging, notices and commits |
| `config/` | Existing examples and OS exclusion templates |
| `fixtures/` | Shared test inputs and expected results |
| `./scratch/rust/` | Ignored local experiments, librclone builds and disposable test data |
| `android/` | Future app, storage permissions and native bindings |

Keep planning separate from execution inside `mynas-core`. Given a source,
its settings and a time, the library should be able to describe a sync
without running it. Given a version listing, it should be able to identify
what would be pruned without deleting anything.

## Installation and app decisions

Core owns configuration validation, source selection, diagnostics,
schedule decisions, locks and transfers. The CLI parses arguments, observes
the network, renders reports and sends optional Hammerspoon alerts.
`mynas doctor` reports local findings in text or JSON. `mynas schedule`
uses embedded librclone and runs once. Platform timers remain external.

The Mac mini passed the installation, PATH, merged configuration and
offline preview checks with 0.1.50. Apple Terminal verified NAS read access
using the dedicated known-hosts file. The Codex shell reported no route
to the same host. See [terminal guidance](skills/terminal.md).

Remaining work

- Align the MacBook CLI with the release, move the five schedule values
  into its `mynas.conf` with the `SCHEDULE_` prefix and verify PATH,
  the offline preview and NAS read access. Check for callers of
  `mynas-rs` before retiring it.
- Make the Mac app an optional control panel. Show installation health,
  network status and backup history. Detect a missing CLI independently.
  Retire the bundled CLI once the shared installation works.

**Open packaging question.** A shared CLI avoids duplicate executables.
Whether one installer delivers the CLI and optional app together is undecided.

## Release manifest

`mynas-core` generates schema 1 from the release version, target OS and
architecture, librclone pin and supported Spoon version. `mynas manifest`
prints it without loading user configuration. The build writes
`dist/release.json` and the macOS CLI archive includes the same file.
The standalone binary needs no accompanying file for ordinary checks.

`mynas doctor` compares the running binary with its embedded requirements.
Pass `--manifest FILE` to compare with a different release. The file must
match the platform, schema, component list and required flags. It cannot
choose local paths or commands. Doctor reads local metadata only. It
doesn't fetch updates or execute other installed copies of mynas.

The CLI hint and doctor resolve `~/.local/bin/mynas` and compare it with
the running executable. For another copy, they read the installed app's
version or look for the CLI's literal version line in the first 128 MiB of
a standalone binary. A missing marker gives an unknown version.

| Component | What doctor checks |
| --- | --- |
| Required CLI and core | Running package versions. The two must agree. |
| Required librclone | Whether support was built in and the exact build pin. Use `pixi run librclone-version` for a runtime check. |
| Optional macOS app | Short version from the packaged XML Info.plist in `~/Applications/mynas.app`. |
| Optional MyNas Spoon | Version declared in `~/.hammerspoon/Spoons/MyNas.spoon/init.lua`. |

In `doctor --json`, version findings carry `required`, `status`, `expected`
and `actual` (null if absent). Exact matches are `current`. Within one
major and minor series, a lower patch is `outdated` and a higher patch
is `newer`. Both produce warnings. Different series and mismatched
librclone pins are `incompatible`. A `missing` or incompatible required
component fails the check. Optional components can be absent, and a
version mismatch produces a warning. A missing or invalid explicit
manifest fails the check.

## How the CLI uses librclone

The [librclone C interface](https://github.com/rclone/rclone/blob/master/librclone/README.md)
is experimental. Pin the library version and use matching C declarations.

### Integration test

Create a fresh directory under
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

- The [core test](crates/mynas-core/src/librclone_tests.rs) checks the mirror,
  empty directories, template and device exclusions, the active log exclusion,
  saved file contents after replacement and deletion, and an unchanged rerun.
- The [isolated test](crates/mynas-cli/tests/isolated/main.rs) runs the
  production CLI with a private `RCLONE_CONFIG`. It lists versions,
  searches history, and checks append-only outcome logging and disabled logging.
  It blocks the first destination with a file and verifies exit code 1.
  With zero versions configured, the failed source keeps its history
  and the next source syncs and removes its dated versions.

`check-isolated` runs the two integration tests on their own. The
[logging tests](crates/mynas-cli/tests/isolated/logging.rs) use a small
[ZIP fixture](fixtures/duplicates.zip) with repeated names to exercise
duplicate warnings. The history test seeds a dated version, updates the
mirror and verifies that the old and new contents remain accessible.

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

Run `pixi run test` to check the [fixed retention cases](fixtures/retention.json).
Run `pixi run check-isolated` to verify removals in disposable storage.

## Development workflow

Use Pixi from the repository root and Rust from rustup. Regenerate
`Cargo.lock` with Cargo and `pixi.lock` with Pixi.

| Task | Purpose |
| --- | --- |
| `mynas` | Run the full CLI with librclone |
| `mynas-local` | Check, list or preview without a native archive |
| `check` | Run the Rust checks and Ruff on the Python development tools |
| `check-rust` | Check Rust formatting, run Clippy and test the workspace |
| `check-isolated` | Exercise local transfers and backup history |
| `build` | Build the standalone CLI in `dist/mynas` |
| `package-macos` | Build the macOS archive and Finder app |

## Migration record

On 2026-12-29 a standalone Rust backup, history search and manual Finder
recovery succeeded on Apple silicon macOS. Linux backup and recovery
remain unverified. The last Python default and its lockfile are in Git
at `v0.1.33`. To inspect that release without changing the current checkout,
run `git worktree add --detach ../mynas-python v0.1.33`. From that directory,
`pixi run mynas --version` identifies the old CLI. Its transfers require
a separate rclone executable. Use only one writer per backup destination.

## Android follow-up

First test access to phone media and a transfer to an isolated destination.
Repeat the core library test on Android before choosing how to package
librclone. Keep storage permissions and app lifecycle handling in the app.

For [media ingest](TANK.md), preserve the append-only rule. Copy and verify
files in the tank. Never apply mirror sync or version pruning there.
