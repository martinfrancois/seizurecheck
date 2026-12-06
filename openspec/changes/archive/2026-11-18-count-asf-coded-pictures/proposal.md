## Why

ASF payloads hold pictures that FFmpeg skips after overstated packet padding. The existing
media-object count excludes H.264, HEVC, MPEG-4 Part 2 and MPEG-2 video, so the command returns
verdicts on fewer pictures. This closes [issue 243](https://github.com/martinfrancois/seizurecheck/issues/243).

## What Changes

Count coded pictures in complete selected-video media objects for these four codecs, with
bounded storage. Refuse a file when FFmpeg hands on fewer pictures. Keep header-only objects
out of the count and document layouts where no independent count is available.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: ASF completeness includes supported coded-picture layouts.

## Impact

Only the decoder, its generated fixtures and completeness documentation change. Analysis
rules and versions stay unchanged. No new dependency or alternative ASF demuxer is introduced.
