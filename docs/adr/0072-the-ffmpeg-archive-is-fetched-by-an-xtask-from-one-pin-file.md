---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The FFmpeg archive is fetched by an xtask from one pin file

Narrowed by [ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md):
the release programs are built for musl Linux and with the static C runtime for Windows, so the pin
file also holds those three archives, eight in all.

## Context and Problem Statement

`seizurecheck-decode` links a decode-only static build of FFmpeg
([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md)). A public helper repository builds
it for each platform and publishes the libraries as release archives, and seizurecheck downloads them
pinned by version and checksum
([ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md)). Its first release is
`v9.0.2-1`: FFmpeg 9.0.2 with dav1d 1.5.4 and zlib 1.4, one `tar.xz` archive per Rust target and
a `checksums.txt` with a SHA-256 and a SHA3-256 line per archive. The local CI container, the
three hosted jobs and a maintainer's machine must all get the same archive. Where is the pin
written, and what downloads and checks the archive?

## Decision Drivers

* A version that is written twice drifts, so the release and the digests are written once.
* A build must not use the network: `build.rs` of a crate runs on every build, also offline.
* `ci/run` must work without network once the libraries are there.
* The same command must work in the Linux container, on macOS and on Windows.
* A digest mismatch must stop the build before anything is unpacked.
* Renovate must be able to propose a newer release.

## Considered Options

* A `cargo xtask` task that reads one pin file
* Download in the build script of `seizurecheck-decode`
* A shell script
* Commit the archives to the repository
* The FFmpeg of the machine, found with pkg-config

## Decision Outcome

Chosen option: "A `cargo xtask` task that reads one pin file", because it is one command on every
platform, runs only when asked, and keeps the release and the digests in a single file.

* `crates/seizurecheck-decode/ffmpeg-pin.toml` holds the release tag, the address of an archive with
  placeholders for the tag and the target, and one SHA3-256 digest per target. It pins the five
  targets seizurecheck is checked on: x86-64 and ARM64 Linux with glibc, x86-64 and ARM64 macOS, and
  x86-64 Windows with the C runtime DLL.
* `cargo xtask fetch-ffmpeg` downloads the archive of the machine it runs on with `curl`, which
  may only use HTTPS, computes the SHA3-256 digest with the `sha3` crate, and unpacks with `tar`
  only when the digest matches. It unpacks beside the target directory and moves the result into
  place at the end.
* The target directory is the one `FFMPEG_DIR` names, the variable the build of `ffmpeg-sys-next`
  reads. `.cargo/config.toml` sets it to `target/ffmpeg`. `ci/Containerfile` sets it to a
  directory in the build volume, so the container writes nothing into the checkout.
* The task writes a stamp file with the address and the digest into the directory. A directory
  whose stamp matches the pin is left alone without any network access. A directory without a
  stamp was not written by the task and is never removed.
* After a fetch the task runs `cargo clean --package ffmpeg-sys-next`, for the dev profile and
  again with `--release`, because Cargo does not see that the libraries changed and would reuse
  the old bindings. `cargo xtask real-footage` builds the program in the release profile.
  From `crates/seizurecheck-decode/fuzz` the task then runs
  `cargo clean --package ffmpeg-sys-next --release --target <host> --locked`.
  Use the host triple from `rustc -vV`. The two earlier commands leave this workspace's
  own target directory untouched ([issue 486, stale bindings in the second workspace](https://github.com/martinfrancois/seizurecheck/issues/486)).
* `ci/check.sh` runs the task before Clippy and the tests, so `ci/run` and the hosted jobs need no
  step of their own.
* A custom manager in `renovate.json` reads the tag from the pin file. Its updates are never
  merged automatically, because the digests must be replaced by hand.
* `.cargo/config.toml` sets `MACOSX_DEPLOYMENT_TARGET` to 11.0, the oldest macOS the libraries are
  built for.

### Consequences

* Good, because moving to another build changes one file.
* Good, because a wrong or replaced archive is refused before `tar` reads it.
* Good, because `seizurecheck-core` and every crate that does not link FFmpeg build without the
  archive.
* Bad, because a maintainer who builds outside `ci/check.sh` must run the task once, and again
  after `cargo clean`, which removes the libraries with the rest of the build output.
* Bad, because the task needs `curl` and a `tar` that reads xz on the machine. The CI image has
  both, and so do the macOS and Windows runners.
* Bad, because a program built from this workspace needs macOS 11.0 or newer.
* Neutral, because cross-compiling is not covered: the task fetches for the machine it runs on.

### Confirmation

`cargo xtask fetch-ffmpeg` prints "downloaded, checked and unpacked" on its first run and
"already there" on the second. The unit tests in `xtask/src/ffmpeg.rs` cover the pin file, the
stamp and the refusal to remove a directory the task did not write. The test
`the_linked_ffmpeg_is_the_one_of_the_pinned_build` in
`crates/seizurecheck-decode/tests/decode/facts.rs` compares the version of the linked libraries with
the tag in the pin file.

## Pros and Cons of the Options

### A `cargo xtask` task that reads one pin file

A subcommand of the repository's maintenance crate downloads, checks and unpacks the archive that
a TOML file pins.

* Good, because the task is Rust and behaves the same on the three platforms.
* Good, because the TOML file is read with the `toml` crate and its digests are checked with the
  `sha3` crate, both established libraries.
* Bad, because it calls `curl` and `tar` as programs. A download and an xz reader as crates
  would add a TLS stack and a C library to the build of the maintenance crate.

### Download in the build script of `seizurecheck-decode`

`build.rs` would fetch the archive whenever the crate is built and the libraries are missing.

* Good, because no extra command exists.
* Bad, because a build would use the network, which the build of a dependency must not do and
  which fails in an offline or sandboxed build.
* Bad, because the build script of `ffmpeg-sys-next` runs before the one of `seizurecheck-decode`
  and already needs the libraries.

### A shell script

A script under `ci/` would do the same with `curl`, a checksum tool and `tar`.

* Good, because it needs no compiled code.
* Bad, because it needs a SHA3-256 tool on each platform, and the Windows job would depend on
  the shell that Git for Windows brings.

### Commit the archives to the repository

The archives, 8 to 10 MB each, would be stored in Git.

* Good, because no download is needed at all.
* Bad, because every update adds about 45 MB to the history for good.

### The FFmpeg of the machine, found with pkg-config

The build would link whatever FFmpeg the machine has installed.

* Good, because nothing is downloaded.
* Bad, because the decoders, their versions and their build options would differ between
  machines, and seizurecheck promises the same verdict everywhere.
* Bad, because a distribution's FFmpeg can contain GPL parts, which
  [ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md) rules out.

## More Information

The crates `ffmpeg-next` 9.0.0 and `ffmpeg-sys-next` 9.0.1 are used with this build. The helper
names `ffmpeg-next` 9.1.0, which was three days old on 2026-11-14 and so inside the seven-day wait
of [ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md). The build
scripts of 9.0.1 and 9.1.1 treat `FFMPEG_DIR` the same way for this layout, and the three
platforms build and pass their tests with 9.0.x.

The helper also publishes archives for musl Linux and for a statically linked Windows C runtime.
They are not pinned, because nothing builds for those targets yet. The package that makes the
release binaries decides whether to add them.
