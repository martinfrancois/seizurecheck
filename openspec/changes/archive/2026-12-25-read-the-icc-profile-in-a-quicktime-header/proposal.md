# Proposal

## Why

[Issue 1002](https://github.com/martinfrancois/seizurecheck/issues/1002): mkvmerge copies the whole sample entry of a
MOV track to Matroska for a codec it has no other handling for. seizurecheck passed over an ICC profile in it, so a file
that gets no verdict in MOV got one in Matroska, on colours that are not its own.

## What Changes

- An ICC profile in a sample entry that is the header of a stream counts like the one in a MOV file.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on a video with an ICC profile covers such a header.

## Impact

The reading of ICC profiles in the decoder. A video without such a header is measured as before.
