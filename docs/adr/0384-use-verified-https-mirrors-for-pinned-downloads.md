---
status: accepted
date: 2026-12-10
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Use verified HTTPS mirrors for pinned downloads

## Context and Problem Statement

Blender returned HTTP 403 when the 0.2.0 release check requested the complete Tears of Steel
film. Linux compared 35 of 55 results. The film and its 19 time ranges needed the missing
372,178,639-byte file. The CI image also needs pinned build tools before it can run any checks.
How should a runner obtain the pinned bytes when its primary source fails? [Release check](https://github.com/martinfrancois/seizurecheck/actions/runs/48545662861/job/149149014908)

## Decision Drivers

* A build tool must match its pinned checksum before it can run.
* A release requires each platform to compare the same bytes against the same results.
* The media catalogue records the source and licence. Keep its existing attribution for each file.
* A checkout must remain usable without downloading the reference videos.

## Considered Options

* Fetch from a verified HTTPS mirror
* Publish footage as release assets
* Store additional footage with Git LFS

## Decision Outcome

Chosen option: "Fetch from a verified HTTPS mirror", because existing hosts serve copies
that match the pins. The primary source stays first. Before adding a mirror, download the
complete file and compare its digest with the pin. The runner repeats that check before using
any copy. The footage catalogue pins SHA3-256 and the CI image pins SHA-256 for rustup-init.
The media repository's manifest and clips use the same pinned commit on both GitHub endpoints.
The CI image tries USTC's Rust mirror if the upstream transfer fails. A checksum mismatch stops
the build before rustup-init runs. [Issue 654](https://github.com/martinfrancois/seizurecheck/issues/654)

### Consequences

* Good, because a cold-cache run recovers when another listed address serves the pinned bytes.
* Bad, because source availability still matters when all listed addresses fail.

### Confirmation

Run `cargo test -p xtask footage::tests`. The tests cover a denied primary download, bad bytes,
failure of every source, a cached file and an offline cache miss. When adding a mirror, record the
addresses and digest comparison in the pull request. For rustup-init, check the full downloads
for amd64 and arm64 against their separate SHA-256 pins in `ci/Containerfile`.

## Pros and Cons of the Options

### Fetch from a verified HTTPS mirror

The catalogue names the alternate address. An HTTPS mirror of the pinned media repository also
names its commit and file in the address.

* Good, because an existing mirror requires no new hosting or changes to the expected results.
* Bad, because two addresses at one provider can fail together, and GitHub's unauthenticated
  contents API has a request limit.

### Publish footage as release assets

The project would publish a versioned copy of each file it has permission to redistribute.

* Good, because a fixed asset can provide a second source when an upstream mirror is unavailable.
* Bad, because maintainers would have to host, attribute and retain hundreds of megabytes of
  video that flashes. The existing project collection publishes short harmless clips.
  [Reference-set storage](0031-reference-set-storage.md)

### Store additional footage with Git LFS

A checkout would point to video objects hosted by an LFS service.

* Good, because Git can version the pointers together with the catalogue.
* Bad, because the project would own the uploads and downloads of those objects although the
  catalogue already identifies the required bytes by digest.
