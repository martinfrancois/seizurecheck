## Why

Counted from the steps the README, `docs/releasing.md` and `release/README.txt` give, a first
verdict from the release page takes 10 or 11 steps: pick the archive by its Rust target
name, download it and `checksums.txt`, compare the SHA-256 by hand, unpack it, remove the
quarantine mark on macOS or unblock the program on Windows, and put it on `PATH`. martinfrancois
asked on 2026-12-09 to make installing easier, "like a script that you execute making it a one
liner in the readme"
([the issue about installing with one line](https://github.com/martinfrancois/seizurecheck/issues/632)).

## What Changes

- `release/install.sh` and `release/install.ps1` install the archive of the user's machine: they
  check it against `checksums.txt`, check the attestation when the GitHub CLI is there, keep the
  licence files beside the program and put it on `PATH`.
- `cargo xtask installers DIR` fills in the version, the repository and the download address.
- The release workflow publishes both scripts with each release, listed in `checksums.txt` and
  covered by the attestation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `release-archive`: a release also publishes the two install scripts.

## Impact

`release/install.sh`, `release/install.ps1`, `xtask/src/installers.rs`, `xtask/src/release.rs`,
`xtask/src/main.rs`, `.github/workflows/release.yml`, `ci/check.sh`, `docs/releasing.md`,
`docs/README.md`, ADR 0378. The program, its options, reports and verdicts do not change. The
README names the install line once a release that holds the scripts is published.
