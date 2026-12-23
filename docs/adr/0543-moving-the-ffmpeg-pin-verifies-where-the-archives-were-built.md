---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Moving the FFmpeg pin verifies where the archives were built

## Context and Problem Statement

`crates/seizurecheck-decode/ffmpeg-pin.toml` pins each archive of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static) by its SHA3-256 digest
([ADR 0072](0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md)). From then on
nothing else can be linked. But whoever moved the pin copied the digests from the `checksums.txt` of
the same release page. If someone had replaced an archive and that file before the pin was taken,
seizurecheck would link their libraries and attest its own release archives with them inside. How
does a pin prove that the helper's workflow built the archives from its tagged commit?
([issue 436](https://github.com/martinfrancois/seizurecheck/issues/436))

## Decision Drivers

* The C libraries read files from strangers, so they are the most exposed code in the program.
* A build must work without an account and without a service beside the download.
* The proof is needed once per pin, when the digests are taken.

## Considered Options

* Verify the build provenance attestation when the pin moves
* Verify it in `cargo xtask fetch-ffmpeg` on every download too
* Build the libraries again and compare

## Decision Outcome

Chosen option: "Verify the build provenance attestation when the pin moves". The steps in
[Dependencies](../agents/dependencies.md#moving-to-another-ffmpeg-build) run
`gh attestation verify` on `checksums.txt` and every archive the pin names, for the helper's
repository and the tag of the release, and only then take the digests. The pull request shows the
output. A release without attestations is not pinned.

### Consequences

* Good, because replacing the files on the release page is no longer enough. The files must come
  from a workflow run of the helper for that tag.
* Bad, because it does not help against a bad commit in the helper that was tagged and built as
  usual. Reviewing the helper's changes stays necessary.
* Bad, because the releases up to v9.0.3-3 have no attestation. The current pin rests on
  its digests alone, and the rule needs the helper's release job to attest what it uploads before
  the next pin.

### Confirmation

The command confirmed every file of seizurecheck's own v0.4.0 that its release workflow attests,
with `--source-ref refs/heads/main` because that workflow runs on `main` and not on a tag. It fails
with "Not Found" for the `checksums.txt` of the helper's v9.0.3-3.

## Pros and Cons of the Options

### Verify the build provenance attestation when the pin moves

Whoever moves the pin runs the GitHub CLI on the downloaded files before copying a digest.

* Good, because each later download is held to the digest of a file that was verified.
* Bad, because a person or an agent has to run it. The output in the pull request shows that they
  did.

### Verify it in `cargo xtask fetch-ffmpeg` on every download too

The task would call `gh` when it is installed.

* Good, because nobody could forget it.
* Bad, because it proves nothing new. The digest already ties the download to the verified file.
* Bad, because the result would depend on whether `gh` is installed and signed in, which it is not
  in the CI image.

### Build the libraries again and compare

A second build of the helper's tag would be compared with the published archives.

* Good, because it needs no trust in the workflow run.
* Bad, because it takes a macOS and a Windows machine for each pin.
