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

#### Scenario: The publish step runs again

- **WHEN** the notes of the release already hold the paragraph
- **THEN** the workflow MUST leave them as they are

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
