# release-archive Specification

## Purpose
Say what a release archive and the notes of a release carry besides the program, so that whoever
has the program can get the source of the FFmpeg it links and rebuild it with a changed FFmpeg.

## Requirements

### Requirement: An archive leads to the source of its FFmpeg

`cargo xtask dist` MUST copy every file of `patches/` of the FFmpeg build it links into
`ffmpeg/patches/` of the archive, beside `ffmpeg/BUILD-INFO` and `ffmpeg/licenses/`. It MUST
write `README.txt` from `release/README.txt` with the release tag of the program and the release
page of the FFmpeg build that `sources` in `crates/seizurecheck-decode/ffmpeg-pin.toml` names.
Why: `docs/adr/0341-a-release-links-the-ffmpeg-source-on-the-release-page-of-its-build.md`.

#### Scenario: An archive is written

- **WHEN** `cargo xtask dist` writes the archive of version 1.2.3
- **THEN** the archive MUST hold each file of the build's `patches/` under `ffmpeg/patches/`
- **AND** its `README.txt` MUST name the release page of the pinned build and link the section
  "Build with a changed FFmpeg" of `docs/releasing.md` at the tag `v1.2.3`

#### Scenario: Something the archive needs is missing

- **WHEN** `release/README.txt` lacks the placeholder of the tag or of the release page, or the
  FFmpeg build has no file in `patches/` or `licenses/`
- **THEN** `cargo xtask dist` MUST write no archive and end with an error that names what is
  missing

### Requirement: The release notes name the FFmpeg licence and source

`cargo xtask release-notes OUT` MUST write to OUT a paragraph that says the program uses FFmpeg
under the LGPL 2.1, links the licence and the release page of the pinned FFmpeg build, and says
where the steps to build with a changed FFmpeg are. The release workflow MUST add that paragraph
once to the end of the notes of the release before it publishes it.

#### Scenario: The paragraph is written

- **WHEN** the pin names the release `v1.2.3-4` and the page `https://example.org/releases/{release}`
- **THEN** the paragraph MUST link `https://example.org/releases/v1.2.3-4` and
  `https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html`

#### Scenario: The publish job runs again

- **WHEN** the publish job runs again for a release that is published already
- **THEN** it MUST stop before it changes the notes or a file of the release

### Requirement: An archive carries the notices of the code in the program

`cargo xtask dist` MUST copy `licenses/FFmpeg-NOTICES.txt` and `licenses/dav1d-NOTICES.txt` of
the FFmpeg build into `ffmpeg/licenses/` of every archive, and MUST stop without an archive when
the build lacks either. The archive of a `*-linux-musl` program MUST hold `musl-COPYRIGHT` from
`release/musl-COPYRIGHT`, and the archives of other targets MUST NOT. Why: the BSD, MIT, ISC and
IJG licences of code in the program ask that a binary copy carry its notices.

#### Scenario: A Linux archive

- **WHEN** `cargo xtask dist` writes the archive of `x86_64-unknown-linux-musl` or
  `aarch64-unknown-linux-musl`
- **THEN** the archive MUST hold `ffmpeg/licenses/FFmpeg-NOTICES.txt`,
  `ffmpeg/licenses/dav1d-NOTICES.txt` and `musl-COPYRIGHT`

#### Scenario: A macOS or Windows archive

- **WHEN** `cargo xtask dist` writes the archive of a macOS or Windows target
- **THEN** the archive MUST hold `ffmpeg/licenses/FFmpeg-NOTICES.txt` and
  `ffmpeg/licenses/dav1d-NOTICES.txt`, and no `musl-COPYRIGHT`

#### Scenario: The FFmpeg build lacks a notices file

- **WHEN** `licenses/` of the FFmpeg build holds files, but no `FFmpeg-NOTICES.txt` or no
  `dav1d-NOTICES.txt`
- **THEN** `cargo xtask dist` MUST write no archive and end with an error that names the
  directory and the missing file

### Requirement: A release publishes an install script for each system

`cargo xtask installers DIR` MUST write `install.sh` and `install.ps1` from their templates in
`release/` into DIR, with the version, the repository and the download address filled in, and
MUST refuse a template that lacks one of them. The release workflow MUST publish both, listed in
`checksums.txt` and covered by the attestation.
Why: `docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md`.

#### Scenario: The scripts of a release are written

- **WHEN** `cargo xtask installers DIR` runs for version 1.2.3
- **THEN** `DIR/install.sh` and `DIR/install.ps1` MUST download from
  `https://github.com/martinfrancois/seizurecheck/releases/download/v1.2.3` and MUST hold no
  placeholder

### Requirement: An install script installs only a checked archive

An install script MUST install the archive of its machine only when its SHA-256 equals its line
in `checksums.txt` and, where `gh` has the `attestation` command, `gh attestation verify`
accepts it with the release's attestation file. It MUST keep the archive's other files beside the
program, and put it on `PATH` for zsh, bash or Windows unless `SEIZURECHECK_NO_MODIFY_PATH` is
not empty.
Why: `docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md`.

#### Scenario: The archive matches checksums.txt

- **WHEN** a script runs on a machine without the GitHub CLI and the archive's SHA-256 equals its
  line in `checksums.txt`
- **THEN** the program MUST be installed with the archive's licence file beside it
- **AND** the script MUST say that the build provenance was not checked

#### Scenario: The archive differs from checksums.txt

- **WHEN** the archive's SHA-256 differs from its line in `checksums.txt`
- **THEN** the script MUST end with an error that says nothing was installed, and MUST install
  nothing

#### Scenario: The GitHub CLI refuses the attestation

- **WHEN** the GitHub CLI is installed and `gh attestation verify` fails
- **THEN** the script MUST end with an error that says nothing was installed, and MUST install
  nothing

#### Scenario: The install destination belongs to the user

- **WHEN** another command already occupies the intended command path, or a Windows install or
  backup folder already exists without the installer's marker
- **THEN** the script MUST refuse to replace it and leave its contents intact

#### Scenario: The script runs twice

- **WHEN** `install.sh` runs twice for a user whose `PATH` lacks `~/.local/bin` and whose shell is
  zsh
- **THEN** `.zshrc` MUST hold the line that adds `~/.local/bin` to `PATH` once

### Requirement: The Windows program is available as a portable ZIP

`cargo xtask dist` for Windows x86-64 MUST write both the existing `.tar.gz` and a `.zip` with the same base name. The ZIP MUST contain the same files at the same paths, with identical file contents. Given the same tar archive, rebuilding the ZIP MUST reproduce its bytes. The release MUST publish the ZIP with its SHA-256, SHA3-256 and build attestation.

#### Scenario: A Windows release is built

- **WHEN** a release builds `x86_64-pc-windows-msvc`
- **THEN** the ZIP contains `seizurecheck.exe` under the same versioned directory as the tar archive
- **AND** every notice, licence, FFmpeg patch and build record in the tar archive is present in the ZIP
- **AND** the published checksums and build attestation cover the ZIP

#### Scenario: A Linux or macOS release is built

- **WHEN** the release builds a Linux or macOS target
- **THEN** it writes only the tar archive for that target

### Requirement: The archive README links the output guides

The archive's `README.txt` MUST link the guide to reading the output and the list of what a
pass does not cover at the release tag.

#### Scenario: A reader opens the README of a release

- **WHEN** `cargo xtask dist` writes the archive of version 1.2.3
- **THEN** `README.txt` links `docs/reading-the-output.md` and `docs/what-a-pass-does-not-cover.md`
  at the tag `v1.2.3`

### Requirement: An archive carries the licence of the self-test's clips

The `NOTICE` that `cargo xtask dist` puts into every archive MUST hold the licence text of the Trace
Center's test media, because the program holds clips made from them and the BSD 3-Clause License asks
that a binary copy carry its notice.

#### Scenario: An archive is written

- **WHEN** `cargo xtask dist` writes the archive of any target
- **THEN** its `NOTICE` holds the text of `crates/seizurecheck-testgen/vendor/pse-test-media/LICENSE`

### Requirement: Each archive passes its self-test

`cargo xtask smoke-test --archive` MUST run the program of the archive with `--self-test` and fail
when its exit code is not 0. The release workflow MUST run this smoke test on each archive on the
platform the archive is for, and the self-test of the program that Windows extracts from the ZIP,
before anything is published.

#### Scenario: A program gives another verdict on a platform

- **WHEN** the self-test of an archive's program exits with 1
- **THEN** the smoke test fails and prints the cases the self-test lists

### Requirement: A release has the schema of its JSON report

The release workflow MUST publish `report.schema.json`, a copy of
`crates/seizurecheck-report/schema/report.schema.json` at the tag of the release, listed in
`checksums.txt` and covered by the attestation.
Why: `docs/adr/0662-each-release-has-the-schema-of-its-json-report.md`.

#### Scenario: A stored report is checked later

- **WHEN** the program of release 1.2.3 wrote a report
- **THEN** `https://github.com/martinfrancois/seizurecheck/releases/download/v1.2.3/report.schema.json`
  MUST be the schema that states the report's `schema_version`

#### Scenario: The release files are built without publishing

- **WHEN** the release workflow is started by hand
- **THEN** its files MUST hold `report.schema.json`, and `checksums.txt` MUST have its lines
