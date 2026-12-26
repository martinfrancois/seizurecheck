---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Five release archives, with musl for Linux and the static C runtime for Windows

Narrowed by [ADR 0294](0294-the-macos-and-windows-programs-ship-unsigned.md): martinfrancois decided
that the macOS and Windows programs stay unsigned, which settles the signing question this record
leaves to [issue 44 about signing the macOS programs](https://github.com/martinfrancois/seizurecheck/issues/44).

Narrowed by [ADR 0379](0379-the-windows-release-also-ships-a-zip.md), which adds a ZIP alongside
the Windows tar archive.

Narrowed by [ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md): the Linux programs allocate with
mimalloc in place of musl's allocator.

## Context and Problem Statement

The FFmpeg helper's release `v9.0.2-1` has eight archives: Linux with glibc and with musl, each
for x86-64 and ARM64; macOS for ARM64 and x86-64; Windows for x86-64 with the C runtime DLL
(`/MD`) and with the static C runtime (`/MT`). It has none for ARM64 Windows. seizurecheck promises
one download that works ([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md)) and must
meet the LGPL with each release
([ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md)). Which archives does a seizurecheck
release have, in which format, and what is in each?

## Decision Drivers

* A user downloads one file for their platform and runs it, without installing a library or a
  runtime.
* Every platform gives the same verdicts ([ADR 0019](0019-go-public-bar.md), part 4).
* Each archive carries the licences and the FFmpeg facts the records require.
* Few new dependencies ([ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md)).

## Considered Options

* Five archives: musl Linux, both macOS, static-runtime Windows, all `.tar.gz`
* Eight archives, one per FFmpeg archive
* Five archives with glibc Linux
* Five archives with `.zip` for Windows

## Decision Outcome

Chosen option: "Five archives: musl Linux, both macOS, static-runtime Windows, all `.tar.gz`",
because each platform then has exactly one file that needs nothing installed, and the
measurement found no reason against musl.

The targets are `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`,
`aarch64-apple-darwin`, `x86_64-apple-darwin` and `x86_64-pc-windows-msvc` built with
`-C target-feature=+crt-static` against the helper's `crt-static` archive. `TARGETS` in
`xtask/src/dist.rs` is the list. Each archive `seizurecheck-<version>-<target>.tar.gz` holds one
directory of the same name with:

* `seizurecheck`, or `seizurecheck.exe` on Windows;
* `README.txt` from `release/README.txt`: how to run it, what macOS and Windows ask before the
  first run of a program that is not signed, and what the archive holds;
* `LICENSE` and `NOTICE` of seizurecheck;
* `THIRD-PARTY.txt`, the licence of every crate in the program, written by `cargo-about` 0.9.3
  from `release/about.toml` and `release/about.hbs` and committed as `release/THIRD-PARTY.txt`.
  `ci/check.sh` writes it again and fails when it differs;
* `ffmpeg/BUILD-INFO` of the FFmpeg build: version, configure flags, the URL and SHA-256 of each
  source archive, the build commands;
* `ffmpeg/licenses/`: the licence texts of FFmpeg, dav1d and zlib from the FFmpeg build.

The release also publishes `checksums.txt` with a SHA-256 and a SHA3-256 line per file, in the
form `cksum --check` of GNU coreutils reads, as the FFmpeg helper does. SHA3-256 is the project's
hash; the SHA-256 line is there because `sha256sum`, `shasum` on macOS, `Get-FileHash` on Windows
and GNU coreutils before 9.8 cannot check SHA3.

macOS archives are not signed or notarised, which needs martinfrancois's Apple developer account.
`release/README.txt` says how to remove the quarantine mark, and
[issue 44](https://github.com/martinfrancois/seizurecheck/issues/44) asks martinfrancois to decide
on signing.

### Consequences

* Good, because the Linux program runs on any distribution. It ran with `--version` and gave the
  pinned report of the smoke test in an image built `FROM scratch` that holds the program and
  nothing else.
* Good, because the Windows program needs no Visual C++ runtime.
* Bad, because the musl program was 2.8% slower than the glibc one in the measurement below.
* Bad, because ARM64 Windows has no archive until the helper builds one; x86-64 Windows programs
  run there under emulation.
* Bad, because `.tar.gz` is not what Windows users usually get. Windows 10 (1803) and newer ship
  `tar.exe`, and Windows 11 opens the format in Explorer.

### Confirmation

`TARGETS` in `xtask/src/dist.rs` lists the five targets. Its tests check that the pin file has
the FFmpeg archive of each, that the release workflow builds each and no other, and what an
archive holds.

## Pros and Cons of the Options

### Five archives: musl Linux, both macOS, static-runtime Windows, all `.tar.gz`

One archive per platform, as described above.

* Good, because it meets every driver.
* Bad, because musl's memory allocator costs a little speed.

### Eight archives, one per FFmpeg archive

seizurecheck would mirror the helper and publish glibc and musl Linux and both Windows runtimes.

* Good, because users with glibc would get the faster program.
* Bad, because a user must choose between two files that do the same, and the `/MD` program
  fails to start without the Visual C++ runtime.

### Five archives with glibc Linux

The Linux program links glibc dynamically and needs glibc 2.28 or newer, as the helper's glibc
archive states.

* Good, because it was 2.8% faster in the measurement below.
* Bad, because it does not run on musl distributions such as Alpine, nor on a glibc older than
  2.28, nor in an image without a C library.

### Five archives with `.zip` for Windows

The Windows archive would be a `.zip`, which every Windows version opens.

* Good, because it is what Windows users expect.
* Bad, because `zip` 9.4.1 with only its deflate feature adds 14 entries to `Cargo.lock`, itself
  included (among them `getrandom`, `nix`, four `wasm-bindgen` crates and `bumpalo` 3.20.4,
  published 2026-11-13 and so inside the seven-day wait), where `tar` adds 2 (`tar` and
  `filetime`).

## More Information

Speed of musl against glibc, measured on 2026-11-14 on a 24-core x86-64 machine shared with
other work: both programs built with `cargo build --release --target <target>` in the CI image
at commit 5250b88 against the helper's `v9.0.2-1` archives, run three times each in turn on a
generated 1280 by 720 H.264 test file of 17 MB, every rule set. glibc: 38.1, 39.0 and 38.8 s.
musl: 40.2, 39.3 and 39.6 s. The means are 38.6 and 39.7 s, a difference of 2.8%, which is
within reach of the noise of a shared machine and too small to outweigh one file for every
distribution.

The Rust standard library for the musl target is added to the CI image in `ci/Containerfile`,
for the image's own architecture only: each release archive is built on a machine of its own
architecture.
