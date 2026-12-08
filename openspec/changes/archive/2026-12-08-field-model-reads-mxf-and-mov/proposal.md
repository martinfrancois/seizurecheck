## Why

A strobe of 24 flashes a second, sampled as a 1080i25 camera takes its fields, passes ITU-R BT.1702-3 and Ofcom when
it is delivered in MXF or MOV: the field model that catches it admitted only FFV1 in AVI and
MPEG-2 in a transport stream
([issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)). When the model refused
a file, nothing said why.

## What Changes

- The field model admits MPEG-2, H.264, ProRes and DNxHD in MXF, MP4 and MOV files. MXF times
  each picture by the track's edit rate, MP4 and MOV by a sample table that gives every picture
  the same duration. The field order comes from the decoder's flag on each picture.
- A file the model refuses names the condition it does not meet and what in the file showed it:
  in the summary, as `fields_not_measured` in the JSON report and in the HTML report.
  `presentation.stopped` gives the reason in the same words.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: the files the model reads, and the words of a refusal.
- `command-line`: interlaced MXF and MOV files are measured as frames and as fields.
- `report`: why the fields of an interlaced file were not measured.
- `decoding`: an MP4 or MOV file whose sample table contradicts itself is damaged.

## Impact

- `crates/seizurecheck-decode`: the container clock of MXF, MP4 and MOV, a reason for every
  refusal, the sample table read in `mp4.rs`.
- `crates/seizurecheck-cli`: the reason in the summary and the reports.
- `crates/seizurecheck-report`: `fields_not_measured`, the HTML note, the schema.
- An interlaced MXF, MP4 or MOV file the model admits takes a second pass at twice the frame
  rate. The report of an interlaced file the model refuses gains `fields_not_measured`.
