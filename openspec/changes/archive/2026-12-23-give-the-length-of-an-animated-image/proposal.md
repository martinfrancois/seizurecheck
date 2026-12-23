# Proposal

## Why

The report gives the length of the loop seizurecheck analysed as the length of an animated image, so a
GIF of 10 s is "15 s long". A failure in a repeated pass has a time past the end of the file, and
nothing says which frames of the file it falls on
([issue 412](https://github.com/martinfrancois/seizurecheck/issues/412)).

## What Changes

- **BREAKING** `video.duration` in the JSON report is the length of one pass of an animated image. The
  new field `video.loop_duration` holds the length it had before. The schema version rises to 3.0.
- Each time in the JSON report gains `pass`, with the number of the pass and the time in the file.
- The summary and the HTML report give both lengths, and say for a failure or a warning past the first
  pass where it lies in the file.
- **BREAKING** `Video` of the report crate and `Notes` of the decode crate gain a public field.
- No verdict, failure or exit code changes, and each time keeps its seconds.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the two lengths and the pass of a time.
- `command-line`: both in the summary.

## Impact

The decoder's notes, the command's mapping and time ranges, the report crate's model, words and schema,
and the documentation.
