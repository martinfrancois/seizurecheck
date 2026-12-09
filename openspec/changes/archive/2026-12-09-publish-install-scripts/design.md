## Context

The release publishes five `.tar.gz` archives built by `cargo xtask dist`, `checksums.txt` with a
SHA-256 and a SHA3-256 line per file in the tagged form of GNU `cksum`, and
`provenance.sigstore.json`. The macOS and Windows programs are unsigned.

## Goals / Non-Goals

**Goals:** one line per system that installs the checked program on `PATH`, with no
administrator rights and no secret in the release workflow.

**Non-Goals:** the README's install line, which waits for a release that holds the scripts;
package managers (issues 310 and 533); running without a terminal (issue 633).

## Decisions

- The scripts are templates in `release/`, filled by an xtask, so the version, the repository and
  the address are written in one place each and a test fills them as the release does.
- The scripts are release files, so `releases/latest/download/install.sh` serves the script of
  the newest release, which names that release's archives without asking the GitHub API.
- `gh attestation verify --bundle` with the release's own attestation file needs no sign-in, so
  every machine with `gh` gets the provenance check.
- The program stays in a folder with the archive's other files, the licence notices among them;
  `~/.local/bin` gets a link to it.

## Risks / Trade-offs

The Windows script runs in the hosted Windows job only; its registry change of the user's `Path`
is not run by any test, because a test must not change the machine's settings.
