# Proposal

## Why

[Issue 917](https://github.com/martinfrancois/seizurecheck/issues/917): a recording that joins SD and HD
programmes changes its colour tags partway. So does a video without colour tags that grows from SD to HD, in
the way it is read. Players show both, and seizurecheck gave them no verdict.

## What Changes

- Such a video is analysed once in each of its colour descriptions, with the other pictures converted to it. A
  failure counts where it reaches a part stored in the description of the run.
- H.264, HEVC, AV1 and MPEG-4 Part 2 streams whose headers each state every number in which they differ are read.
- A change between SDR and HDR and interlaced video still give no verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: pictures in other colours, and the headers that may differ.
- `command-line`: a new requirement on colours that change partway.

## Impact

The colour code of the decoder, a new conversion in the core, the run of the command, its interpretations and the
report. A video whose colours stay the same is read as before.
