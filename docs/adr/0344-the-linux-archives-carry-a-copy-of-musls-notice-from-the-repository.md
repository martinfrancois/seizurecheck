---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The Linux archives carry a copy of musl's notice from the repository

## Context and Problem Statement

The Linux release programs are built for `x86_64-unknown-linux-musl` and
`aarch64-unknown-linux-musl` and link musl, the C library, statically
([ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)). musl is
under the MIT licence, which asks that its copyright notice and permission notice go with all
copies, so each Linux archive has to carry musl's `COPYRIGHT`, as
[the issue about the missing notices](https://github.com/martinfrancois/seizurecheck/issues/399)
found. Rust's musl targets bundle musl: Rust 1.99.1, which `rust-toolchain.toml` pins, builds them
with musl 1.2.5 (`MUSL=musl-1.2.5` in `src/ci/docker/scripts/musl.sh` of rust-lang/rust at the
tag `1.99.1`). No build step of this repository downloads musl.

Where does `cargo xtask dist` take musl's notice from?

## Decision Drivers

* Every Linux archive carries the notice of the musl in its program.
* A release build downloads nothing that the repository does not pin.
* A change of musl does not pass unnoticed.

## Considered Options

* A copy of musl's `COPYRIGHT` in the repository
* Download musl's source archive at the version Rust names, and take its `COPYRIGHT`

## Decision Outcome

Chosen option: "A copy of musl's `COPYRIGHT` in the repository", because a release build then
downloads and pins no source archive of musl for one text file that changes rarely.

`release/musl-COPYRIGHT` is the `COPYRIGHT` of musl 1.2.5. `cargo xtask dist` packs it as
`musl-COPYRIGHT` into the archive of each target whose name ends in `-linux-musl`, and into no
other. "musl's notice" in `docs/agents/dependencies.md` makes the pull request that raises Rust
check which musl the new Rust builds with, and replace the file when the version changed.

### Consequences

* Good, because the archives carry musl's notice without a download.
* Bad, because the copy goes stale when a Rust update moves to another musl and the person who
  raises Rust skips the rule. Nothing checks it automatically.

### Confirmation

`every_archive_holds_the_notices_and_each_musl_archive_musls_notice` in `xtask/src/dist.rs` writes
the archive of each release target and checks that the two musl targets, and only they, hold
`musl-COPYRIGHT`, with the SHA3-256 of musl 1.2.5's `COPYRIGHT`. The file was compared byte for
byte with `COPYRIGHT` in musl's release archive `musl-1.2.5.tar.gz` (SHA-256
`a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4`).

## Pros and Cons of the Options

### A copy of musl's `COPYRIGHT` in the repository

`release/musl-COPYRIGHT` holds the file, and `cargo xtask dist` packs it.

* Good, because a release build reads one file from the repository and downloads nothing more.
* Bad, because a test pins the file's digest, which the pull request that replaces the file
  raises by hand.
* Bad, because the copy does not follow Rust's musl by itself: the rule in
  `docs/agents/dependencies.md` has to.

### Download musl's source archive at the version Rust names

`cargo xtask dist` would download `musl-<version>.tar.gz` from musl.libc.org at the version Rust's
build names, check it against a pinned digest, and pack the `COPYRIGHT` inside it.

* Good, because the notice would follow musl when the pinned digest and version move.
* Bad, because a release build would download and pin a 1 MB archive for a text file, and the
  version and digest would still have to be raised by hand with Rust.
