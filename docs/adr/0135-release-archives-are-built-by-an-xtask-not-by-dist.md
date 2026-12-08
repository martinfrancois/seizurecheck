---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Release archives are built by an xtask, not by dist

## Context and Problem Statement

A release ships one archive per platform with the `seizurecheck` program, which links a pinned
static FFmpeg build ([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md),
[ADR 0072](0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md)). Each archive
must carry what the LGPL and the project's records require
([ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md)): FFmpeg's licence text, its source
reference and its configure flags, taken from the FFmpeg build of that platform, plus a check
that those flags enable no GPL or non-free part. The repository is private and its hosted
Actions budget is used up, so the release workflow cannot run now. Whatever it does must be a
command a maintainer runs and checks on their own machine.

`dist` (formerly `cargo-dist`, axodotdev, 2,154 stars, version 0.34.0 released 2026-11-02) is
the established tool that plans, builds, packs and publishes Rust release archives and
generates the workflow for it. Can it build seizurecheck's archives without a fork of its generated
workflow, or does seizurecheck need a release command of its own?

## Decision Drivers

* One command builds the archive of a target, in the workflow and on a maintainer's machine
  alike, so the local run is the evidence for the workflow.
* The archive takes files from the FFmpeg build of its own platform and refuses a build with a
  GPL or non-free configure switch.
* A rebuild of the same commit gives the same bytes, so anyone can compare a published archive
  with their own build.
* Linux builds run in the pinned CI image
  ([ADR 0003](0003-run-ci-checks-in-a-pinned-container-image.md)).
* Actions are pinned by commit, permissions are the least that works, and nothing runs a script
  downloaded without a check.

## Considered Options

* `dist` with build-setup steps
* A `cargo xtask dist` of seizurecheck's own
* A shell script per platform

## Decision Outcome

Chosen option: "A `cargo xtask dist` of seizurecheck's own", because it is the only option that
meets all five drivers: dist built and linked the program, but its archives differ from build to
build, and the FFmpeg files and the licence check would still need a step outside it.

`cargo xtask dist --target <target>` fetches the FFmpeg archive the pin file names for that
target, refuses it unless `BUILD-INFO` states "LGPL version 2.1 or later" and its FFmpeg
configure command has none of `--enable-gpl`, `--enable-nonfree` and `--enable-version3`, builds
`seizurecheck-cli` with `--locked --release --target <target>`, and writes
`dist/seizurecheck-<version>-<target>.tar.gz`. Every entry of the archive gets the commit time
(`SOURCE_DATE_EPOCH`), owner 0 and mode 0644 or 0755, and the entries are sorted, so the bytes
depend on the contents only. rustc gets `--remap-path-prefix` for the checkout and for Cargo's
download directory, so the program does not depend on where it was built. The workflow
`.github/workflows/release.yml` calls this command on each platform, through `ci/run` on Linux.

### Consequences

* Good, because the Linux archive the workflow builds can be rebuilt with the same command and
  compared byte for byte.
* Good, because the licence check and the FFmpeg files live in one place with unit tests in
  `xtask/src/dist.rs`.
* Good, because the two workflows, about 260 lines together, are written for this repository,
  with every action pinned by commit and no `curl | sh`.
* Bad, because seizurecheck maintains its own packing code, about 420 lines in `xtask/src/dist.rs`
  without its tests, where dist would bring
  installers, Homebrew formulae and update checks for free. None of those is wanted now
  (package managers are out of scope until the repository is public).
* Bad, because two new crates enter `Cargo.lock` for the packing, `tar` and `filetime`, and
  `flate2`, which the workspace already locked, becomes a direct dependency of the maintenance
  crate.

### Confirmation

`cargo test -p xtask` runs the tests of `xtask/src/dist.rs`: the licence check refuses each
forbidden switch, the archive holds the listed files, and two archives of the same contents are
identical. `docs/releasing.md` has the rebuild that compares an archive with a published one.

## Pros and Cons of the Options

### `dist` with build-setup steps

dist plans and builds the archives from `dist-workspace.toml`, and a `github-build-setup` file
adds steps that fetch FFmpeg before its build step. Measured on 2026-11-14 in a scratch copy of
the repository at commit 5250b88, with dist 0.34.0:

* Good, because `dist plan` lists one archive per target for `seizurecheck-cli`, once
  `[package.metadata.dist] dist = true` is set: the workspace's `publish = false` hides it
  otherwise.
* Good, because `dist build --artifacts=local --target x86_64-unknown-linux-musl` in the CI
  image, with `FFMPEG_DIR` pointing at the helper's musl archive, linked a static program that
  runs.
* Good, because `github-action-commits` can pin each action by commit, and
  `github-attestations = true` attests the archives.
* Bad, because two runs of `dist build` on the same commit gave two archives with different
  SHA-256 digests (`cc71d0d2...` and `4762211f...`): every entry carries the time of the build.
* Bad, because the generated workflow (296 lines) installs dist in each job with
  `curl ... cargo-dist-installer.sh | sh` and Rust with `curl https://sh.rustup.rs | sh`, without
  a checksum, and builds Linux on the runner's own compiler rather than the pinned CI image.
* Bad, because the archive's extra files come from fixed paths of the package (`include`). The
  FFmpeg build information and licence texts differ per target, so a step outside dist would
  copy them into place and run the licence check, locally and in the workflow, and dist's build
  would no longer be the one command.
* Bad, because the generated workflow must be regenerated with every dist update and checked
  for what changed.

### A `cargo xtask dist` of seizurecheck's own

The decision described above.

* Good, because it meets every driver, and the local run and the workflow run the same code.
* Bad, because the packing code is seizurecheck's to maintain.

### A shell script per platform

`ci/release.sh` for Linux and macOS and a PowerShell script for Windows, calling `cargo build`,
`tar` and a checksum tool.

* Good, because it needs no Rust code.
* Bad, because GNU tar and the bsdtar of macOS and Windows take different flags for sorted
  entries and fixed times, so the archives would differ by platform tool, and the checks of the
  licence and the files would exist twice.

## More Information

The local evidence for the chosen option is in `docs/releasing.md` and in the pull request that
added it. The release workflow has not run on GitHub yet: what its first run must confirm is
listed in the issue that `docs/releasing.md` links.
