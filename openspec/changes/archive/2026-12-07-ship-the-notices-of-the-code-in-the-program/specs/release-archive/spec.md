## ADDED Requirements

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
