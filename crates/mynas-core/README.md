# Testing the librclone binding

For a first build on Apple silicon, follow the [Mac toolchain guide](../../GOBANG.md).

Run these commands from the repository root with Rust, Clippy, rustfmt and
a host C compiler installed.

```sh
pixi run build-librclone
pixi run check-rust
```

The first command uses a separate Pixi environment with Go. It fetches
the [rclone module](https://github.com/rclone/rclone/tree/v1.76.1/librclone)
at the tag in `librclone.version`. It builds a static library and its C
header under `scratch/rust/<version>/<os>-<arch>/`. The archive includes
[logging.go](librclone/logging.go). The builder keeps a copy alongside it
to detect a stale build. Rerun `pixi run build-librclone` if the hook changes.

Repeat the second command during Rust development. It uses the installed
Rust toolchain and links the existing archive without invoking Go. After
clearing scratch or changing the pin, run the build again. When changing
the version, check the generated `librclone.h` against `src/ffi.rs`.

The integration test starts a copy of the test binary with an empty
configuration, a private home and an empty directory as its search path.
That process checks the version, lists a local file, calls a missing
method and repeats the listing. It then verifies a real local sync and
the contents of the version history. The parent removes only its test directory.

See [isolated backups](../../RUST.md#run-the-isolated-backups) for the
multi-source failure test and the Rust/Python round trip.

## Which versions am I using?

Run `pixi run mynas-rs --version` for the two package versions and the
library pin. Use `pixi run mynas-rs-local --version` without an archive.
That build leaves out the Go runtime, which can create an rclone
configuration directory during startup.

- [mynas-core](Cargo.toml) and [mynas-cli](../mynas-cli/Cargo.toml)
  each set their own package version. Bump only the crate that changed.
- The [Python CLI](../../pyproject.toml) keeps its own release version
  during the Rust migration. `pixi run mynas` still runs Python.
- [librclone.version](librclone.version) pins the rclone source tag.
  After building the library, `pixi run librclone-version` enables the
  `librclone` Cargo feature in a separate program. It calls `core/version`
  and fails if the linked version differs from the pin.

## Milestone results

| Target | librclone | Result |
| --- | --- | --- |
| `aarch64-apple-darwin` | v1.76.1 | Passed 2026-12-23 with Rust 1.100.1, Go 1.27.5 and Apple Clang 17 |
| `x86_64-unknown-linux-gnu` | v1.76.1 | Pending a Linux test run |
