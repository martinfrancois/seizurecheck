## Why

A strobe of 24 flashes a second shot on a 1080i25 camera passes ITU-R BT.1702-3 and Ofcom by
default and fails when the fields are measured
([issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)). The fields were measured
only with `--presentation spatial-bob-repeat`, an option with one value that someone with a 1080i
file has no way to know they need
([issue 578](https://github.com/martinfrancois/seizurecheck/issues/578)). Everyone else got the
pass.

## What Changes

- **BREAKING** `--presentation` is gone, with no alias. The library keeps `Presentation` and
  `PresentedVideo`.
- A file with an interlaced frame that the field model admits is measured twice: as frames,
  both fields woven into one picture as decoded, and as fields, each repeated to full height. A
  rule set fails when either measurement fails.
- Each failure and warning of such a file names the measurement that found it, as `found_in`
  in the JSON report, in a sentence in the HTML report and in the summary's words.
- Where the model stops part way through a file, the fields found up to there stay in the
  report, the JSON report says where and why the fields stopped, and the not-checked list keeps
  flashes between the two fields.
- A file the model does not admit from its first picture on, such as an MXF or MOV file, is
  measured as frames as before and keeps the not-checked note. A progressive file gives the
  same report as before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the option goes; an interlaced file the model admits is measured both ways.
- `field-presentation`: the command measures the fields of every file the model admits, next
  to the frames.
- `flash-analysis`: the measured sequence of the fields sits next to that of the frames.
- `report`: the measurement of each failure, where the fields stopped, the not-checked note of
  a file measured both ways.

## Impact

- `crates/seizurecheck-cli`: the arguments, a second decoding and analysis pass for the fields,
  the stills of each measurement, the help.
- `crates/seizurecheck-report`: `found_in`, `RuleSetResult::measured_both_ways`,
  `presentation.stopped`, the HTML sentence and the summary's words, the schema.
- An interlaced file the model admits takes two analyses; a 4 s clip of standard definition took 16.1 s instead of 4.9 s.
