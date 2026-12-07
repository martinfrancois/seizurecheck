## Why

The programs contain code whose licences ask for a notice in the documentation of a binary: FFmpeg
files under BSD, MIT and ISC terms, the libjpeg code that asks for the Independent JPEG Group
credit, dav1d's files with their own copyright lines and two under ISC terms, and, in the static
Linux programs, musl. The archives carried none of these notices
([the issue about the missing notices](https://github.com/martinfrancois/seizurecheck/issues/399),
[the one about dav1d's](https://github.com/martinfrancois/seizurecheck/issues/507)).

## What Changes

- The pin moves to the FFmpeg build v9.0.3-3, whose `licenses/FFmpeg-NOTICES.txt` holds the
  notices of the FFmpeg files it compiled under licences other than the LGPL and the IJG credit,
  whose `licenses/dav1d-NOTICES.txt` holds the copyright lines and ISC notices of dav1d's files,
  and whose patch 0006 leaves three FFmpeg files under the GPL out of the AArch64 libraries.
- `cargo xtask dist` refuses an FFmpeg build without either notices file, and packs musl's
  `COPYRIGHT` into the archives of the two musl targets.
- `release/README.txt` names the three files.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `release-archive`: adds "An archive carries the notices of the code in the program".

## Impact

`crates/seizurecheck-decode/ffmpeg-pin.toml`, `xtask/src/dist.rs`, `release/musl-COPYRIGHT`,
`release/README.txt`, `docs/releasing.md`, `docs/agents/dependencies.md`, ADR 0344. No analysis
rule, analysis version or decoder fixture digest changes. Reports and verdicts are meant to stay
the same; on x86-64 Linux the 23 MPEG-2 samples of FFmpeg's test suite give the same results as
before.
