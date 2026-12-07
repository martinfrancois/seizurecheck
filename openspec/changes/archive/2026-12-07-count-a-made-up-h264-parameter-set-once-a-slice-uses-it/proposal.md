## Why

An H.264 file in MXF that is 1920, 1440, 1280 or 960 pixels wide gets no verdict unless its own
sequence parameter set states the full range and BT.709. FFmpeg's MXF reader makes up a
configuration for every such stream, with a sequence parameter set that states both, and
seizurecheck held it against the stream's own set and refused the pair
([issue 471](https://github.com/martinfrancois/seizurecheck/issues/471)). AVC-Intra and XAVC in
MXF are how much HD material is delivered, and their sets state the narrow range or no colours.
FFmpeg's MOV reader makes up the same set for an AVC-Intra sample entry, and a copy by the ffmpeg
program writes it into the configuration record of an MP4 file.

## What Changes

- A sequence parameter set in the configuration an H.264 stream starts with that is, byte for
  byte, one of the six sets FFmpeg makes up counts in the comparison of colour descriptions from
  the first slice that uses it. A stream that replaces it before its first slice is read with
  the colours of its own sets.
- Every other set counts when it is read, as before: the sets in the packets, the sets of a
  later configuration, and a set of the first configuration that FFmpeg did not make up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on sequence parameter sets that describe the colours differently
  says when a set FFmpeg made up counts.

## Impact

`crates/seizurecheck-decode/src/h264.rs`, the `sha3` crate as a dependency of the decoder and no
longer of its tests alone, fourteen new decoder fixtures, the fixtures README, ADR 0340, ADR 0192
marked as narrowed, `docs/README.md` and the limits page. Files that got no verdict get one. No
verdict that a file had changes, and no analysis rule or reference verdict changes.
