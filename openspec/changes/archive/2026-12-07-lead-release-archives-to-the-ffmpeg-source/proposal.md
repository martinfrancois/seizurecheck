## Why

The release programs link a patched FFmpeg statically. The LGPL 2.1, section 6, asks that whoever
has a program can get that FFmpeg's source with its changes and rebuild the program with a changed
FFmpeg, and FFmpeg's licence checklist asks for a line about it on each download page. A release
archive held neither the patches nor the address of the source, and the steps it promised did not
exist ([the issue about the FFmpeg source of a release](https://github.com/martinfrancois/seizurecheck/issues/400)).

## What Changes

- `cargo xtask dist` copies the build's `patches/` into each archive and writes the tag and the
  release page of the FFmpeg build into `README.txt`.
- `cargo xtask release-notes OUT` writes the paragraph about FFmpeg's licence and source, and the
  release workflow adds it to the notes.
- `docs/releasing.md` gets the steps to build seizurecheck with a changed FFmpeg.

## Capabilities

### New Capabilities

- `release-archive`: what a release archive and the release notes carry besides the program.

### Modified Capabilities

None.

## Impact

`xtask/src/dist.rs`, `xtask/src/ffmpeg.rs`, `xtask/src/release.rs`, `xtask/src/main.rs`,
`crates/seizurecheck-decode/ffmpeg-pin.toml`, `release/README.txt`,
`.github/workflows/release.yml`, `docs/releasing.md`, `docs/agents/dependencies.md`, `README.md`,
ADR 0341. No analysis rule, analysis version, report, verdict or pinned digest changes.
