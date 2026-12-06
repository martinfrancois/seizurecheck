# Proposal

## Why

The analysis core takes decoded frames, and nothing in the workspace can produce them from a file
yet. ADR 0024 (`docs/adr/0024-ffmpeg-built-in-behind-a-small-interface.md`) puts FFmpeg behind a
small interface in a crate of its own, ADR 0026
(`docs/adr/0026-version-1-scope-files-in-verdicts-out.md`) puts every video file FFmpeg can decode
and animated images in scope, and ADR 0027
(`docs/adr/0027-command-defaults-exit-codes-and-report.md`) says that a file which cannot be
analysed is never a pass. The decode-only FFmpeg build of ADR 0030 now has its first release, so
the crate can be built on all three platforms.

## What Changes

- Add the crate `seizurecheck-decode`. It opens a video file or an animated image, reports what the
  file says about itself, and yields the frames in presentation order as the core's frames, with
  the stored code values unchanged and exact integer timestamps.
- Read every pixel format a frame of the core can hold, and refuse any other with its name.
- Take colour tags as stated, refuse a tag the core has no value for, and fill in missing tags by
  a fixed rule that a report can list as an interpretation.
- Put transparent pixels on a white or a black backdrop, repeat animated images for a loop tail,
  give frames exact times also when the container rounds them, and count each of these so a
  report can state it.
- Treat every sign of damage as an error that names the place in the file: a failed call, a
  corrupt packet or frame, an index that points beyond the file, and any error in FFmpeg's log.
- Open only containers that carry their video themselves, and only local files.
- Fetch the pinned FFmpeg build with `cargo xtask fetch-ffmpeg`, checked against a SHA3-256
  digest per platform, before the checks compile.

## Capabilities

### New Capabilities

- `decoding`: what seizurecheck reads from a video file or an animated image, which frames and
  timestamps it hands to the analysis, and when it refuses a file.

### Modified Capabilities

None.

## Impact

- New crate `crates/seizurecheck-decode` with fixtures under `tests/fixtures/`, about 240 KB.
- New dependencies `ffmpeg-next` and `ffmpeg-sys-next`, and with them the binding generator at
  build time. `xtask` gains `toml`, `serde` and `sha3`.
- `deny.toml` accepts the WTFPL for the two binding crates and adds ISC.
- `ci/check.sh`, `ci/Containerfile`, `.cargo/config.toml` and `renovate.json` learn about the
  FFmpeg build. The macOS and Windows jobs build and test the crate when the workflow is started
  by hand.
- `seizurecheck-core` is unchanged and still has no dependency on FFmpeg.
- No verdict changes, so no analysis version is raised.
