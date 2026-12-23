# Proposal

## Why

Where an HEVC file joins two recordings, FFmpeg drops pictures in the middle of the file without a
message. In a bare stream no report said so
([issue 867](https://github.com/martinfrancois/seizurecheck/issues/867)). A pass must not hide pictures
that were never analysed.

## What Changes

- The decoder counts the pictures FFmpeg returned no frame for where a coded video sequence starts.
- The summary, the HTML report, the JSON report and each verdict name them, with the time.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the notes give the dropped pictures.
- `report`: the JSON and the HTML report name them.
- `command-line`: the summary and each verdict name them.

## Impact

The decoder, the report and the command crates, three bare fixtures, one in a transport stream and two in MP4, and
the documentation. No verdict changes.
