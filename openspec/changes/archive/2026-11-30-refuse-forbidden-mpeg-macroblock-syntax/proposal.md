## Why

seizurecheck does not read the macroblocks of MPEG-1 and MPEG-2 video. FFmpeg does, and FFmpeg 9.0.2
decodes five kinds of macroblock syntax that the standards forbid without an error. Hand-built
streams with each of them got a verdict, and for one of them, dual prime in a B macroblock
predicted in both directions, libmpeg2 shows other pictures than FFmpeg.
[Issue 166](https://github.com/martinfrancois/seizurecheck/issues/166) asks for a test or a reason
for every value the macroblock decoder takes without a check.

## What Changes

- The FFmpeg build seizurecheck links moves to a release whose MPEG decoder refuses, under
  `err_detect=explode`: dual prime outside a P picture, a picture that ends in skipped
  macroblocks, an MPEG-2 intra DC below zero, an MPEG-1 DC differential of 9 bits or more, and
  macroblock stuffing in MPEG-2.
- A file with one of them is damaged: no verdict, exit code 2 and no report.
- 37 fixtures, with decoder and command tests, pin these refusals, the refusals FFmpeg gave
  already for a skip or a slice that leaves its place, and the controls that must decode.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: forbidden MPEG macroblock syntax ends the decoding as damage.

## Impact

`crates/seizurecheck-decode/ffmpeg-pin.toml`, new decoder fixtures and tests, the macroblock
inventory, ADR 0183 and the limits page. No code of seizurecheck, no analysis rule, analysis version
or reference verdict changes.
