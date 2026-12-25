# Proposal

## Why

[Issue 979](https://github.com/martinfrancois/seizurecheck/issues/979): FFmpeg leaves out pictures of a VVC stream
without a message, where a sequence starts or where the stream starts inside a longer one. seizurecheck analysed the
pictures that were left and did not say that others are missing.

## What Changes

- The report of a VVC video says how many pictures FFmpeg left out at its start.
- It also says how many it dropped later, and when, as for an HEVC video.
- Where the stream marks pictures as not to be shown, they count too, and the report says that they can.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the pictures of a VVC stream that do not come back, and the one on HEVC no longer
  says that other video gets no such note.
- `command-line` and `report`: the requirements on dropped pictures hold for VVC too.

## Impact

The packets and frames of VVC in the decoder, and the words on dropped pictures in the reports. No verdict changes.
