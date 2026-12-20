## Why

The docs tell a user to check the frame count in the report against what they expect, and the
report gives none. A delivery QC record also states the format, such as MPEG-2 4:2:2 in MXF at 25
frames per second, top field first, so it can be matched against the delivery spec. Today the
operator has to probe the file with another tool. See
[issue 409](https://github.com/martinfrancois/seizurecheck/issues/409).

## What changes

- The JSON report's `video` gains `frames`, `frame_rate`, `scan`, `codec`, `container` and
  `stream`, and `schema_version` becomes 1.1.
- The HTML report's "About this report" box gives the frame count with the size and duration, and
  a "Format" line with the codec, the container, the stream, the rate and the scan.
- The summary gets a footer line labelled "Video" with the same facts, so a pass takes 16 lines.
- **BREAKING** for programs that use the Rust library: `seizurecheck_report::Video` and
  `seizurecheck_decode::Notes` gain public fields.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `report`: the schema version, what the report says about the video, and a new requirement for
  the frame count and format.
- `command-line`: the summary has a line for the video.

## Impact

The decoder keeps a second grid for the rate the file states when FFmpeg gives another
`r_frame_rate`. The command, both reports, the schema, the example reports, the docs and the
README demo text change. No verdict changes.
