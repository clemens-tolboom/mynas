# Testing the librclone binding

Follow the [Linux and macOS build instructions](../../RUST.md#build-librclone)
to install the tools, build the library and run the Rust tests.

## Build files and cache

[The builder](../../bin/build_librclone.py) downloads the rclone tag in
[`librclone.version`](librclone.version). It writes four files under
`scratch/rust/<version>/darwin-arm64/` or `scratch/rust/<version>/linux-amd64/`.

| File | Purpose |
| --- | --- |
| `librclone.a` | Static archive containing rclone and the Go runtime |
| `librclone.h` | Generated C declarations for the exported functions |
| `logging.go` | Copy of the [logging hook](librclone/logging.go) compiled into the archive |
| `flags.json` | Go version and flags used for the build |

Run `pixi run build-librclone` after changing the pin, hook, Go version
or build flags, or clearing `scratch/`. The builder reuses matching
outputs. [Cargo's build script](build.rs) locates the archive for the
target, checks the hook and links the library without running Go.

The build and release notice generator share the Go module cache at
`scratch/go/pkg/mod`. The compiler cache stays in Go's usual location.
Check the paths with `pixi run -e librclone go env GOPATH GOMODCACHE GOCACHE`.

## How Rust calls Go

The builder enables [cgo](https://pkg.go.dev/cmd/cgo) with `CGO_ENABLED=1`
and runs `go build -buildmode=c-archive`. When upgrading rclone, compare the
generated header with the handwritten declarations in [ffi.rs](src/ffi.rs).
From the repository root, inspect the exports for the current pin.

```sh
grep '^extern .*Rclone' scratch/rust/"$(cat crates/mynas-core/librclone.version)"/*/librclone.h
```

[The Rust interface](src/lib.rs) calls `RcloneInitialize` once per process.
For example, `Rclone::rpc` passes `core/version` and `{}` to `RcloneRPC`.
Rust copies any returned string and releases the original with
`RcloneFreeString`, including on failure. It checks for status 200 before
reading the version from the JSON response. Dropping the binding calls
`RcloneFinalize` after the last request.

## Integration test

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
| `x86_64-unknown-linux-gnu` | v1.76.1 | Build succeeded 2026-12-28. Test results unconfirmed. |
