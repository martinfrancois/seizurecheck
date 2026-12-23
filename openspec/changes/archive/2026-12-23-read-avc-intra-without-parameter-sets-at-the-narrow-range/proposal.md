# Proposal

## Why

[Issue 495](https://github.com/martinfrancois/seizurecheck/issues/495): an AVC-Intra stream may leave
out its parameter sets. FFmpeg decodes it with a set it supplies itself, which states the full range, and
seizurecheck measured the frames at that range. AVC-Intra pictures have the narrow range, so a flash
measured smaller than a display shows it and could pass.

## What Changes

- **BREAKING** An H.264 stream whose first slice uses a parameter set FFmpeg made up is read as one that
  states no colours: at the range its container states, and at the narrow range where it states none.
- **BREAKING** Such a stream in a container that states the full range gets no verdict, because a stream
  copy of the ffmpeg program writes that range there from the made-up set.
- **BREAKING** Such a stream with an alternative transfer characteristics message gets no verdict.
- Such a stream in a container that states the narrow range gets a verdict. It got none before.
- Each verdict lists the interpretation `avc-intra-without-parameter-sets`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the colours of a stream FFmpeg decodes with a parameter set it made up.
- `command-line`: the interpretation that names it.

## Impact

`crates/seizurecheck-decode` and its fixtures, the interpretations of `crates/seizurecheck-cli`, and
the analysis version of all six rule sets. The formats of the reports stay the same.
