# GOBANG — Build librclone for Rust on a Mac

Go compiles rclone into a library that Rust can call directly.
Go also generates a small C header that describes how to call it.
Apple Clang handles the C part. You don't need GNU GCC.

This guide is for **Apple silicon Macs**. It builds and tests the Rust
library in this repository. The everyday `mynas` command still runs Python.
Start with a copy of the mynas project folder. Everything runs directly
on the Mac, so you can leave Docker and Podman closed.

## Already have the tools?

Open Terminal in the folder containing `pixi.toml` and `Cargo.toml`.
Run each command separately. If one fails, stop there.

```sh
pixi run build-librclone
pixi run check-rust
```

The first command builds the library once. The second runs the Rust
checks. Look for `test local_rpc ... ok`. That's the test that actually
calls rclone. After editing Rust, repeat only `pixi run check-rust`.

## Start from a fresh Mac

### 1. Check the Mac and install Apple's tools

```sh
uname -m
xcode-select -p
/usr/bin/cc --version
```

Look for `arm64`, a developer tools directory and `Apple clang`.
If the tools are missing, run the following command and finish the
installation in the window that opens.

```sh
xcode-select --install
```

Repeat the checks above. Apple's [Command Line Tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/)
are enough. They include Clang and the tools that link compiled code
together. You can skip the full Xcode app.

### 2. Install Pixi and Rust

[Pixi](https://pixi.prefix.dev/latest/installation/) reads `pixi.toml`
and sets up the project's tools. If you already use Homebrew, run
`brew install pixi`. Otherwise use the macOS installer in the Pixi guide.

Install [rustup](https://rustup.rs/) with the default stable Rust
toolchain. It supplies Rust and Cargo, the Rust build and test tool.
If you already have Pixi and Rust, skip the installers.

Open a new Terminal window and check that the tools are available.

```sh
pixi --version
rustup show active-toolchain
rustc --version
cargo --version
cargo fmt --version
cargo clippy --version
```

For this Mac, the Rust toolchain name should contain
`aarch64-apple-darwin`. If formatting or linting tools are missing,
run `rustup component add rustfmt clippy`.

### 3. Build the Go library once

In Terminal type `cd` followed by a space, drag the project folder from Finder
into Terminal and press Return. Check you're in the right folder.

```sh
ls pixi.toml Cargo.toml
pixi run build-librclone
```

Allow time and internet access for the first build. Pixi installs Python
and Go in a separate project environment called `librclone`. Python runs
[the build script](bin/build_librclone.py). Go downloads the
[pinned rclone version](crates/mynas-core/librclone.version) and its
dependencies, then compiles them. You don't need a system-wide Go install.
If you see `rattler` in a file path, that's the package cache Pixi uses.

The `librclone` environment sets `GOPATH` to this checkout's `scratch/go`
and keeps downloaded modules in `scratch/go/pkg/mod`. The build and the
release notice generator share this cache. Go's compiler cache stays in
its usual macOS location. Other projects keep their own Go settings.
Check the paths with `pixi run -e librclone go env GOPATH GOMODCACHE GOCACHE`.

The first command shows the two Rust package versions and the pin,
the rclone release we chose to build. The second asks the actual library
for its version. The last lists the files for the current pin, `v1.76.1`.

```sh
pixi run mynas-rs --version
pixi run librclone-version
ls -lh scratch/rust/v1.76.1/darwin-arm64/
```

| File | What's inside |
| --- | --- |
| `librclone.a` | Compiled rclone code and the Go runtime. Rust links it into the full CLI and the integration tests. |
| `librclone.h` | A text file describing the C functions and the result they return. |
| `logging.go` | A copy of the mynas logging hook compiled into this archive. |
| `flags.json` | Go version and build flags used to decide when to rebuild. |

Keep all four files. The build script reuses the archive when the Go
version, flags and [logging hook](crates/mynas-core/librclone/logging.go) match. Run
`pixi run build-librclone` again after updating from an older build,
changing the hook or pin, or clearing `scratch/`. A Linux machine needs
its own build. Check the
[test results](crates/mynas-core/README.md#milestone-results) for each platform.

### 4. Test the Rust side

```sh
pixi run check-rust
```

This checks formatting, runs Clippy to catch common Rust mistakes,
then builds and runs the tests. The first run may download Rust packages.
The [integration test](crates/mynas-core/tests/librclone.rs) itself
works offline, with a temporary home, an empty rclone configuration
and an empty executable search path.

It checks the library version, lists a local file, deliberately calls
an unknown method and lists the file again. A successful second listing
shows that the same process recovered from the error. No NAS, cloud
account, rclone executable or HTTP server is needed for this test.

## How Rust calls Go through C

```text
Build once
  rclone source (Go)
      |  go build -buildmode=c-archive, with cgo and Apple Clang
      +-- librclone.a  -> linked into the full Rust CLI and tests
      +-- librclone.h  -> reference for the declarations in ffi.rs

During the test, inside one process
  Rust test -> Rclone::rpc -> RcloneRPC -> Go code in librclone
            <- Rust result <- status and JSON
```

[Go's cgo tool](https://pkg.go.dev/cmd/cgo) lets Go expose functions
using C's rules for passing arguments and returning results. Rust
understands those rules too. The Rust code that describes and calls
these C functions is the **binding**.

This command shows the four functions exported by
[librclone](https://github.com/rclone/rclone/blob/v1.76.1/librclone/README.md).

```sh
grep '^extern .*Rclone' scratch/rust/v1.76.1/darwin-arm64/librclone.h
```

| Function | What Rust uses it for |
| --- | --- |
| `RcloneInitialize` | Start the library once per process. |
| `RcloneRPC` | Send a method name and JSON parameters. Receive a status and a JSON response. |
| `RcloneFreeString` | Release the original response after copying it into Rust memory, even on failure. |
| `RcloneFinalize` | Finish after the last call. |

For example, the test passes `core/version` and `{}` to `RcloneRPC`.
The method name tells rclone what to do. The empty JSON object means
there are no extra options. Rust checks for status `200` (success),
then reads the version from the response.

The Rust declarations in [ffi.rs](crates/mynas-core/src/ffi.rs) are
hand-written. When upgrading librclone, compare them with the new header.
[build.rs](crates/mynas-core/build.rs) tells Cargo where to find the
archive. [lib.rs](crates/mynas-core/src/lib.rs) gives callers a safe
Rust interface and turns failed calls into errors.

## If Go can't find the C compiler

We saw this error on the first Mac build.

```text
cgo: C compiler "arm64-apple-darwin20.0.0-clang" not found
```

The Go package in Pixi looked for a compiler under that specific name.
Apple supplies it as `clang`. Check the Apple tools first.

```sh
xcrun --find clang
/usr/bin/clang --version
```

The build script normally selects `cc` for C and `c++` for C++.
On this Mac both select Apple Clang. If your shell points to another
compiler, choose Apple's tools explicitly for just this command.

```sh
CC=/usr/bin/clang CXX=/usr/bin/clang++ pixi run build-librclone
```

`CC` and `CXX` tell [Go which compilers to use](https://pkg.go.dev/cmd/go#hdr-Compiling_packages_and_dependencies).
The script enables the C interface with `CGO_ENABLED=1`.
The override leaves your shell settings unchanged. It also leaves an
already cached build in place.

## Other common surprises

- **`go: command not found`** in Terminal is normal with this setup.
  Check the project copy with `pixi run -e librclone go version`.
- **`run pixi run build-librclone first`** means Cargo couldn't find
  the archive. Run the build in step 3 and check the output directory.
- **`pixi run check` only shows Python tests.** Use
  `pixi run check-rust` for the Rust binding.
- **`rclone version` works but the archive is missing.** That command
  checks the separate rclone program. Step 3 builds the library Rust uses.
